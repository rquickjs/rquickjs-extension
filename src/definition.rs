use rquickjs::{
    module::{Declarations, Exports},
    Ctx, JsLifetime, Result, Runtime,
};

#[cfg(feature = "futures")]
use rquickjs::AsyncRuntime;
#[cfg(feature = "futures")]
use std::future::Future;

/// Defines a JavaScript module, context globals, or runtime resources.
///
/// Register the extension and its options with
/// [`ExtensionsBuilder::with_extension`](crate::ExtensionsBuilder::with_extension).
///
/// ```
/// use rquickjs_extension::{Extension, Extensions, Module};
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
/// let extensions = Extensions::builder()
///     .with_extension::<Greeting>(())
///     .build()?;
/// # Ok::<(), rquickjs_extension::BuildError>(())
/// ```
pub trait Extension: Send + Sync + 'static {
    /// Configuration passed to runtime callbacks and cloned into each context.
    ///
    /// Options are stored by Rust type. Use a distinct type for each configured extension.
    type Options: for<'js> JsLifetime<'js> + Clone + Send + Sync + 'static;

    /// Identifies this extension in dependency requirements, independently of import names.
    fn id() -> &'static str;

    /// Extension IDs that must appear earlier in registration order, across all scopes.
    fn required_extensions() -> &'static [&'static str] {
        &[]
    }

    /// The importable JavaScript module, or `None` for an extension without a module.
    fn module() -> Option<&'static Module<Self::Options>> {
        None
    }

    /// Set up runtime-wide resources.
    fn setup(_runtime: &Runtime, _options: &Self::Options) -> Result<()> {
        Ok(())
    }

    /// Set up globals and other context-local state.
    ///
    /// The provided options enter context userdata only after this method succeeds.
    fn setup_context(_ctx: &Ctx<'_>, _options: &Self::Options) -> Result<()> {
        Ok(())
    }

    /// Release context-local resources.
    ///
    /// Must support cleanup after failed setup and repeated cleanup attempts.
    fn shutdown_context(_ctx: &Ctx<'_>) -> Result<()> {
        Ok(())
    }

    /// Release runtime-wide resources.
    ///
    /// Must support cleanup after failed setup and repeated cleanup attempts.
    fn shutdown(_runtime: &Runtime, _options: &Self::Options) -> Result<()> {
        Ok(())
    }
}

/// Defines a JavaScript module, context globals, or runtime resources for an async runtime.
///
/// Register the extension and its options with
/// [`AsyncExtensionsBuilder::with_extension`](crate::AsyncExtensionsBuilder::with_extension).
///
/// Methods can be implemented with `async fn`; their futures need not be `Send`.
///
/// ```
/// use rquickjs::{Ctx, Result};
/// use rquickjs_extension::{AsyncExtension, AsyncExtensions, Module};
///
/// struct Greeting;
/// impl AsyncExtension for Greeting {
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
///
///     async fn setup_context(ctx: &Ctx<'_>, _: &Self::Options) -> Result<()> {
///         ctx.globals().set("greeting", "hello")
///     }
/// }
///
/// let extensions = AsyncExtensions::builder()
///     .with_extension::<Greeting>(())
///     .build()?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[cfg(feature = "futures")]
pub trait AsyncExtension: Send + Sync + 'static {
    /// Configuration passed to runtime callbacks and cloned into each context.
    ///
    /// Options are stored by Rust type. Use a distinct type for each configured extension.
    type Options: for<'js> JsLifetime<'js> + Clone + Send + Sync + 'static;

    /// Identifies this extension in dependency requirements, independently of import names.
    fn id() -> &'static str;

    /// Extension IDs that must appear earlier in registration order, across all scopes.
    fn required_extensions() -> &'static [&'static str] {
        &[]
    }

    /// The importable JavaScript module, or `None` for an extension without a module.
    fn module() -> Option<&'static Module<Self::Options>> {
        None
    }

    /// Set up runtime-wide resources.
    fn setup(
        _runtime: &AsyncRuntime,
        _options: &Self::Options,
    ) -> impl Future<Output = Result<()>> {
        async { Ok(()) }
    }

    /// Set up globals and other context-local state.
    ///
    /// The provided options enter context userdata only after this method succeeds.
    fn setup_context<'js>(
        _ctx: &Ctx<'js>,
        _options: &Self::Options,
    ) -> impl Future<Output = Result<()>> {
        async { Ok(()) }
    }

    /// Release context-local resources.
    ///
    /// Must support cleanup after failed setup and repeated cleanup attempts.
    fn shutdown_context<'js>(_ctx: &Ctx<'js>) -> impl Future<Output = Result<()>> {
        async { Ok(()) }
    }

    /// Release runtime-wide resources.
    ///
    /// Must support cleanup after failed setup and repeated cleanup attempts.
    fn shutdown(
        _runtime: &AsyncRuntime,
        _options: &Self::Options,
    ) -> impl Future<Output = Result<()>> {
        async { Ok(()) }
    }
}

/// Declares and evaluates an importable JavaScript module.
pub struct Module<O = ()> {
    /// Declare the module's exported names.
    pub declare: fn(&Declarations) -> Result<()>,
    /// Assign exports using the current context's options.
    pub evaluate: for<'js> fn(&Ctx<'js>, &Exports<'js>, &O) -> Result<()>,
    /// Canonical JavaScript import name, independent of the extension ID.
    pub name: &'static str,
}
