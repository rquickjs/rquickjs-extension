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
pub use self::installation::AsyncInstalledExtensions;
pub use self::installation::{InstallationError, InstalledExtensions};
pub use self::loader::{
    BuildError, ExtensionBuilder, ExtensionScope, Extensions, ModuleLoader, ModuleResolver,
};

mod definition;
mod installation;
mod loader;
mod macros;
mod wrapper;
