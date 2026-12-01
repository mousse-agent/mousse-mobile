mod app_session;
mod cache;
mod direct;
pub use direct::{
    LocalNetworkBrowse, LocalNetworkBrowser, LocalNetworkOutcome, MobileDirectKind,
    MobileDirectProblem,
};
mod perf;
pub use perf::*;
mod composer_text;
mod emoji;
mod identity;
mod media_cache;
mod pairing;
mod session;
mod status;
pub use app_session::*;
pub use composer_text::*;
pub use emoji::*;
pub use media_cache::{media_cache_clear, media_cache_open};
pub use session::*;
pub use status::*;

pub use identity::{IdentityError, MobileIdentity, PlatformIdentitySigner};
pub use pairing::*;

use mousse_net_core::{PROTOCOL_MINOR_VERSION, PROTOCOL_VERSION};

uniffi::setup_scaffolding!();

/// The linked mousse-net wire protocol, as major.minor.
#[uniffi::export]
pub fn engine_protocol() -> String {
    format!("{PROTOCOL_VERSION}.{PROTOCOL_MINOR_VERSION}")
}

#[cfg(target_os = "android")]
mod android_tls;
mod links;
mod message_text;
pub use message_text::*;
mod routes;
pub use links::*;
