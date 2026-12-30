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
#[cfg(test)]
pub(crate) use ui::{
    is_blocked_remote_project_path, is_blocked_remote_project_path_with_home,
    REMOTE_PUBLISH_INTERVAL,
};
pub(crate) use ui::{RemotePill, RemotePublished};
