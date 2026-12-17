//! Ремонт прев'ю у Провіднику. Спільний для Shybka та окремої програми `shybka-preview`.
#![cfg(windows)]
mod repair;
pub use repair::*;
