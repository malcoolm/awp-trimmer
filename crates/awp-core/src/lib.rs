//! Jádro AWP Trimmeru: model displejů a sestav, výpočet výřezů a řezů. Bez závislosti na OS.

pub mod adjacency;
pub mod arrange;
pub mod bezel;
pub mod crop;
pub mod cut;
pub mod display;
#[cfg(test)]
mod fixtures;
pub mod layout;
pub mod library;
pub mod setup;
pub mod size;
pub mod slice;
pub mod store;
pub mod tuning;
pub mod view;
