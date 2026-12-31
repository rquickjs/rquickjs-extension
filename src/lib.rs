//! An extension system for rquickjs
//!
//! This is a complement to [rquickjs](https://github.com/DelSkayn/rquickjs)
//! to allow the ecosystem to create more unified Rust extensions.
//!
//! The goal was to create a more generic version of
//! [`ModuleDef`](rquickjs::module::ModuleDef)
//! that would allow it to have options and/or set global values.

#[cfg(feature = "futures")]
pub use self::definition::AsyncExtension;
pub use self::definition::{Extension, Module};
#[cfg(feature = "futures")]
pub use self::lifecycle::AsyncExtensionsLifecycle;
pub use self::lifecycle::{ExtensionsLifecycle, LifecycleError};
#[cfg(feature = "futures")]
pub use self::loader::{AsyncExtensionScope, AsyncExtensions, AsyncExtensionsBuilder};
pub use self::loader::{
    BuildError, ExtensionScope, Extensions, ExtensionsBuilder, ModuleLoader, ModuleResolver,
};

mod definition;
mod lifecycle;
mod loader;
mod macros;
mod module;
mod registration;
