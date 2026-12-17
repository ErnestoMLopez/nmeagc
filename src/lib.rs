//! NMEA GNSS data client and visualizer.
//!
//! The application is exposed as a library so that the TUI can also be started from examples.

pub mod app;
pub mod cli;
pub mod event;
pub mod frames;
pub mod gnss;
pub mod logging;
pub mod nmea;
pub mod replay;
pub mod setup;
pub mod terminal;
pub mod theme;
pub mod ui;
pub mod widgets;
