//! Core of the evolving harness test bed.
//!
//! A *round* probes a model for the functions it needs, grows the harness
//! registry with those functions, then asks the model for its final answer.
//! Every phase is appended to a durable JSONL audit log.

pub mod analyze;
pub mod answer;
pub mod bench;
pub mod core;
pub mod defaults;
pub mod events;
pub mod harness;
pub mod http;
pub mod judge;
pub mod json;
pub mod model;
pub mod needs;
pub mod ports;
pub mod prompt;
pub mod quality;
pub mod revision;
pub mod round;
pub mod state;
pub mod tasks;
pub mod tools;
pub mod verify;
pub mod wait;
