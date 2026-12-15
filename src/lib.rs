//! buzz-meet: Google Meet for Buzz channels.
//!
//! - [`google`]: OAuth (loopback + PKCE, refresh tokens) and the Meet REST API.
//! - [`keystore`]: per-person credentials in the OS keychain (`buzz-meet` CLI).
//! - [`settings`]: what each person's meetings start automatically.
//! - [`buzz`], [`config`], [`commands`]: the `meet-bot` relay bot.

#![warn(missing_docs)]
#![cfg_attr(test, allow(clippy::disallowed_methods, clippy::disallowed_macros))]

pub mod buzz;
pub mod commands;
pub mod config;
pub mod google;
pub mod keystore;
pub mod settings;

/// Install `aws-lc-rs` as the process-level rustls crypto provider.
///
/// Both `ring` and `aws-lc-rs` are linked (WebSocket and HTTP stacks pull in
/// different ones), so rustls cannot pick one by itself and would panic on the
/// first TLS connection. Buzz's own CLI does the same (it picks `ring`, which
/// newer rustls deprecates for lacking post-quantum key exchange). Calling it
/// twice is harmless.
pub fn install_crypto_provider() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
}
