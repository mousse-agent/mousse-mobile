mod identity;
pub use identity::{IdentityError, MobileIdentity, PlatformIdentitySigner};

use mousse_net_core::{PROTOCOL_MINOR_VERSION, PROTOCOL_VERSION};

uniffi::setup_scaffolding!();

/// The linked mousse-net wire protocol, as major.minor.
#[uniffi::export]
pub fn engine_protocol() -> String {
    format!("{PROTOCOL_VERSION}.{PROTOCOL_MINOR_VERSION}")
}
