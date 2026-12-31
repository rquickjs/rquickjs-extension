//! Configurable JavaScript modules, globals, and runtime resources for [`rquickjs`].
//!
//! Register extensions with [`Extensions::builder`], then call [`Extensions::setup`]
//! for a runtime. Use `AsyncExtensions::builder()` for an async runtime.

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
