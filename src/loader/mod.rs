use rquickjs::{
    loader::{Loader, Resolver},
    module::Module as JsModule,
    Ctx, Result,
};

#[cfg(feature = "futures")]
pub use self::builder::{AsyncExtensionScope, AsyncExtensionsBuilder};
pub use self::builder::{ExtensionScope, ExtensionsBuilder};
pub use self::error::BuildError;
pub use self::loader::ModuleLoader;
pub use self::resolver::ModuleResolver;

#[cfg(feature = "futures")]
use crate::registration::AsyncRegistration;
use crate::registration::SyncRegistration;

mod builder;
mod error;
#[allow(clippy::module_inception)]
mod loader;
mod resolver;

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

/// Configured extensions for a [`Runtime`](rquickjs::Runtime).
///
/// Create with [`Self::builder`], then call [`Self::setup`] to use them in a runtime.
///
/// For an async runtime, use `AsyncExtensions::builder()` instead.
///
/// ```
/// use rquickjs::{Context, Runtime};
/// use rquickjs_extension::{globals_only, Extensions};
///
/// struct Greeting;
/// globals_only!(Greeting, "greeting", |globals| {
///     globals.set("greeting", "hello")
/// });
///
/// let runtime = Runtime::new()?;
/// let mut lifecycle = Extensions::builder()
///     .with_extension::<Greeting>(())
///     .build()?
///     .setup(&runtime)?;
/// let context = Context::full(&runtime)?;
/// lifecycle.setup_context(&context)?;
/// context.with(|ctx| {
///     assert_eq!(ctx.eval::<String, _>("greeting")?, "hello");
///     Ok::<_, rquickjs::Error>(())
/// })?;
/// lifecycle.shutdown()?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[must_use = "extension definitions must be installed into a runtime"]
pub struct Extensions<R = ModuleResolver, L = ModuleLoader> {
    pub(crate) base: ExtensionsBase<R, L>,
    pub(crate) registrations: Vec<SyncRegistration>,
}

impl Extensions {
    /// Create a builder for extensions implementing [`Extension`](crate::Extension).
    pub fn builder() -> ExtensionsBuilder {
        ExtensionsBuilder::default()
    }
}

impl<R, L> Extensions<R, L> {
    /// Add a fallback resolver and loader for imports not handled by these extensions.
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

/// Configured extensions for an [`AsyncRuntime`](rquickjs::AsyncRuntime).
///
/// Create with [`AsyncExtensions::builder`], then call [`Self::setup`] to use them in a runtime.
///
/// For a sync runtime, use [`Extensions::builder`] instead.
///
/// ```
/// use rquickjs::{AsyncContext, AsyncRuntime};
/// use rquickjs_extension::{globals_only, AsyncExtensions};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// # tokio::runtime::Builder::new_current_thread().enable_all().build()?.block_on(async {
/// struct Greeting;
/// globals_only!(Greeting, "greeting", |globals| {
///     globals.set("greeting", "hello")
/// });
///
/// let runtime = AsyncRuntime::new()?;
/// let mut lifecycle = AsyncExtensions::builder()
///     .with_extension::<Greeting>(())
///     .build()?
///     .setup(&runtime).await?;
/// let context = AsyncContext::full(&runtime).await?;
/// lifecycle.setup_context(&context).await?;
/// context.with(|ctx| {
///     assert_eq!(ctx.eval::<String, _>("greeting")?, "hello");
///     Ok::<_, rquickjs::Error>(())
/// }).await?;
/// lifecycle.shutdown().await?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// # })
/// # }
/// ```
#[cfg(feature = "futures")]
#[must_use = "extension definitions must be installed into a runtime"]
pub struct AsyncExtensions<R = ModuleResolver, L = ModuleLoader> {
    pub(crate) base: ExtensionsBase<R, L>,
    pub(crate) registrations: Vec<AsyncRegistration>,
}

#[cfg(feature = "futures")]
impl AsyncExtensions {
    /// Create a builder for extensions implementing [`AsyncExtension`](crate::AsyncExtension).
    pub fn builder() -> AsyncExtensionsBuilder {
        AsyncExtensionsBuilder::default()
    }
}

#[cfg(feature = "futures")]
impl<R, L> AsyncExtensions<R, L> {
    /// Add a fallback resolver and loader for imports not handled by these extensions.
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
