//! The platform-independent half of cheese-pointer: how the mouse moves and how it
//! is drawn. Nothing here may depend on a windowing system, so that every
//! platform backend can drive the same animal.

mod camera;
pub mod pet;
pub mod render;
