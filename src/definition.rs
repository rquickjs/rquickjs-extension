use rquickjs::{
    module::{Declarations, Exports},
    Ctx, JsLifetime, Result, Runtime,
};

#[cfg(feature = "futures")]
use rquickjs::AsyncRuntime;
#[cfg(feature = "futures")]
use std::future::Future;

/// A static extension definition with synchronous runtime and context callbacks.
///
/// Register the extension type with its options; no extension instance is created.
/// Options are retained for runtime lifecycle callbacks and cloned into each
/// initialized context after its setup callback succeeds.
///
/// ```
/// use rquickjs_extension::{Extension, ExtensionBuilder, Module};
///
/// struct Greeting;
/// impl Extension for Greeting {
///     type Options = ();
///
///     fn id() -> &'static str { "greeting" }
///
///     fn module() -> Option<&'static Module<Self::Options>> {
///         Some(&Module {
///             name: "greeting",
///             declare: |decl| { decl.declare("message")?; Ok(()) },
///             evaluate: |_, exports, _| {
///                 exports.export("message", "hello")?;
///                 Ok(())
///             },
///         })
///     }
/// }
///
/// let extensions = ExtensionBuilder::new()
///     .with_extension::<Greeting>(())
///     .build()?;
/// # Ok::<(), rquickjs_extension::BuildError>(())
/// ```
pub trait Extension: Send + Sync + 'static {
    /// Configuration retained for runtime callbacks and cloned into context userdata.
    type Options: for<'js> JsLifetime<'js> + Clone + Send + Sync + 'static;

    /// Stable prerequisite identity, independent of module import names.
    fn id() -> &'static str;

    /// Extension IDs that must be registered earlier, across all scopes.
    fn required_extensions() -> &'static [&'static str] {
        &[]
    }

    /// Optional static module metadata. Returning `None` registers no import name.
    fn module() -> Option<&'static Module<Self::Options>> {
        None
    }

    /// Acquire runtime resources after registration checks have succeeded.
    fn setup(_runtime: &Runtime, _options: &Self::Options) -> Result<()> {
        Ok(())
    }

    /// Initialize context globals or userdata before publishing its options.
    fn setup_context(_ctx: &Ctx<'_>, _options: &Self::Options) -> Result<()> {
        Ok(())
    }

    /// Release context resources, tolerating partially completed setup and retries.
    fn shutdown_context(_ctx: &Ctx<'_>) -> Result<()> {
        Ok(())
    }

    /// Release runtime resources, tolerating partially completed setup and retries.
    fn shutdown(_runtime: &Runtime, _options: &Self::Options) -> Result<()> {
        Ok(())
    }
}

/// A static extension definition with asynchronous runtime and context callbacks.
///
/// Register the extension type and its options with `with_async_extension` or
/// `add_async_extension` and install into an [`AsyncRuntime`]. Registration itself
/// is synchronous and does not run lifecycle callbacks or construct an instance.
/// Options have the same constraints as for [`Extension`]. Lifecycle futures
/// need not be `Send`, so implementations can use nonparallel runtimes and
/// ordinary `async fn` methods borrowing the runtime, context, and options.
#[cfg(feature = "futures")]
pub trait AsyncExtension: Send + Sync + 'static {
    /// Configuration retained for runtime callbacks and cloned into context userdata.
    type Options: for<'js> JsLifetime<'js> + Clone + Send + Sync + 'static;

    /// Stable prerequisite identity, independent of module import names.
    fn id() -> &'static str;

    /// Extension IDs that must be registered earlier, across all scopes.
    fn required_extensions() -> &'static [&'static str] {
        &[]
    }

    /// Optional static module metadata. Returning `None` registers no import name.
    fn module() -> Option<&'static Module<Self::Options>> {
        None
    }

    /// Acquire runtime resources after registration checks have succeeded.
    fn setup(
        _runtime: &AsyncRuntime,
        _options: &Self::Options,
    ) -> impl Future<Output = Result<()>> {
        async { Ok(()) }
    }

    /// Initialize context globals or userdata before publishing its options.
    fn setup_context<'js>(
        _ctx: &Ctx<'js>,
        _options: &Self::Options,
    ) -> impl Future<Output = Result<()>> {
        async { Ok(()) }
    }

    /// Release context resources, tolerating partially completed setup and retries.
    fn shutdown_context<'js>(_ctx: &Ctx<'js>) -> impl Future<Output = Result<()>> {
        async { Ok(()) }
    }

    /// Release runtime resources, tolerating partially completed setup and retries.
    fn shutdown(
        _runtime: &AsyncRuntime,
        _options: &Self::Options,
    ) -> impl Future<Output = Result<()>> {
        async { Ok(()) }
    }
}

/// Static JavaScript module metadata. `name` is an import name, not an extension ID.
pub struct Module<O = ()> {
    pub declare: fn(&Declarations) -> Result<()>,
    pub evaluate: for<'js> fn(&Ctx<'js>, &Exports<'js>, &O) -> Result<()>,
    pub name: &'static str,
}
