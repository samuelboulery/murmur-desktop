//! The machinery behind `api::text_model` and `api::aux_models`: the bundled
//! server, the HTTP clients, the downloads and the headless check. Declared
//! from `api/text_model.rs`, so `lib.rs` does not list it.

pub mod client;
pub mod download;
pub mod headless;
pub mod server;
