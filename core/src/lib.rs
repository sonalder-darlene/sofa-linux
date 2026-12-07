//! The core of Sofa for Linux: everything that reads untrusted input (what the user types, the addresses pages
//! ask for) lives here, in plain Rust with no Qt, so it can be tested on its own.
//!
//! The Qt side (`sofa-tv-browser`) only forwards calls to this crate and shows the results.

#![warn(missing_docs)]

pub mod ad_allowlist;
pub mod address;
pub mod ads;
pub mod arrangement;
pub(crate) mod authority;
pub mod background;
pub mod backup;
pub mod blocked;
pub mod bookmark_file;
pub mod clearing;
pub mod dns;
pub mod dns_message;
pub mod dns_providers;
pub mod donations;
pub mod downloads;
pub mod engine_age;
pub mod fetch;
pub mod filter_lists;
pub mod folders;
pub mod hiding;
pub mod history_days;
pub mod library;
pub mod link_menu;
pub mod notice;
pub mod other_apps;
pub mod page_look;
pub mod page_rules;
pub mod pin;
pub mod players;
pub mod pointer_sites;
pub mod popups;
pub mod requests;
pub mod resume;
pub mod settings;
pub(crate) mod sha256;
pub(crate) mod shared_file;
pub mod site_filters;
pub mod sites;
pub mod sqlite;
pub mod stand_in;
pub mod start;
pub mod tabs;
pub mod video;
pub mod video_info;
pub mod webapps;
