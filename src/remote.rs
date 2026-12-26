//! Zero-knowledge E2EE mobile remote bridge for Operon (change 350).

pub(crate) mod agent_view;
pub(crate) mod bridge;
mod config;
pub(crate) mod crypto;
pub(crate) mod protocol;
pub(crate) mod relay_link;
mod ui;

pub(crate) use bridge::*;
pub(crate) use config::*;
pub(crate) use ui::RemotePublished;
#[cfg(test)]
pub(crate) use ui::REMOTE_PUBLISH_INTERVAL;
