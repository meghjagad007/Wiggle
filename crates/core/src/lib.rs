//! What Wiggle is made of, without anything that needs Windows.
pub mod action;
pub mod gesture;
pub mod keys;
pub mod settings;

pub use action::{Action, Facts, Grab, Output, Own};
pub use gesture::{Gesture, Sensitivity};
pub use settings::{Broken, Home, Settings, Theme};
