use rquickjs::{
    loader::{Loader, Resolver},
    module::Module as JsModule,
    Ctx, Result,
};

#[cfg(feature = "futures")]
pub use self::builder::AsyncExtensionsBuilder;
pub use self::builder::ExtensionsBuilder;
pub use self::error::BuildError;
pub use self::loader::ModuleLoader;
pub use self::resolver::ModuleResolver;
#[cfg(feature = "futures")]
pub use self::scope::AsyncExtensionScope;
pub use self::scope::ExtensionScope;
#[cfg(feature = "futures")]
use crate::lifecycle::AsyncRegistration;
use crate::lifecycle::SyncRegistration;

mod builder;
mod error;
#[allow(clippy::module_inception)]
mod loader;
mod resolver;
mod scope;

pub(crate) type ModuleLoadFn = for<'js> fn(Ctx<'js>, Vec<u8>) -> Result<JsModule<'js>>;

pub(crate) struct ExtensionsBase<R, L> {
    pub(crate) resolver: R,
    pub(crate) loader: L,
}

impl<R, L> ExtensionsBase<R, L> {
    fn with_loader<R2, L2>(self, resolver: R2, loader: L2) -> ExtensionsBase<(R, R2), (L, L2)>
    where
        R2: Resolver,
        L2: Loader,
    {
        ExtensionsBase {
            resolver: (self.resolver, resolver),
            loader: (self.loader, loader),
        }
    }
}

/// Validated synchronous definitions, ready to install into a host-supplied runtime.
///
/// Options are retained without running lifecycle callbacks until installation.
/// Context setup and explicit shutdown belong to the returned lifecycle owner.
///
/// Synchronous definitions cannot be installed into an asynchronous runtime:
/// ```compile_fail
/// use rquickjs::AsyncRuntime;
/// use rquickjs_extension::Extensions;
/// let runtime = AsyncRuntime::new().unwrap();
/// Extensions::builder().build().unwrap().setup(&runtime);
/// ```
#[must_use = "extension definitions must be installed into a runtime"]
pub struct Extensions<R = ModuleResolver, L = ModuleLoader> {
    pub(crate) base: ExtensionsBase<R, L>,
    pub(crate) registrations: Vec<SyncRegistration>,
}

/// Validated asynchronous definitions, ready to install into an async runtime.
///
/// Registration is synchronous; lifecycle callbacks run only during installation,
/// context setup, and explicit shutdown.
#[cfg(feature = "futures")]
#[must_use = "extension definitions must be installed into a runtime"]
pub struct AsyncExtensions<R = ModuleResolver, L = ModuleLoader> {
    pub(crate) base: ExtensionsBase<R, L>,
    pub(crate) registrations: Vec<AsyncRegistration>,
}

impl Extensions {
    /// Build definitions for a synchronous runtime.
    pub fn builder() -> ExtensionsBuilder {
        ExtensionsBuilder::default()
    }

    /// Build definitions for an asynchronous runtime.
    #[cfg(feature = "futures")]
    pub fn async_builder() -> AsyncExtensionsBuilder {
        AsyncExtensionsBuilder::default()
    }
}

impl<R, L> Extensions<R, L> {
    /// Append a fallback resolver/loader pair after native extension resolution.
    pub fn with_loader<R2, L2>(self, resolver: R2, loader: L2) -> Extensions<(R, R2), (L, L2)>
    where
        R2: Resolver,
        L2: Loader,
    {
        Extensions {
            base: self.base.with_loader(resolver, loader),
            registrations: self.registrations,
        }
    }
}

#[cfg(feature = "futures")]
impl<R, L> AsyncExtensions<R, L> {
    /// Append a fallback resolver/loader pair after native extension resolution.
    pub fn with_loader<R2, L2>(self, resolver: R2, loader: L2) -> AsyncExtensions<(R, R2), (L, L2)>
    where
        R2: Resolver,
        L2: Loader,
    {
        AsyncExtensions {
            base: self.base.with_loader(resolver, loader),
            registrations: self.registrations,
        }
    }
}
