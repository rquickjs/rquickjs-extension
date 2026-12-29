use rquickjs::{
    module::{Declarations, Exports},
    Ctx, Result,
};

use crate::Installation;

/// A configured extension with an optional JavaScript module and owned installation.
///
/// Options registered with [`ExtensionBuilder`](crate::ExtensionBuilder) must
/// implement `Clone + JsLifetime + Send + Sync + 'static`. They are cloned into
/// each initialized context after its installation callback succeeds.
///
/// ```
/// use rquickjs_extension::{Extension, Module};
///
/// struct Greeting;
/// impl Extension for Greeting {
///     fn id() -> &'static str { "greeting" }
///
///     fn module() -> Option<&'static Module> {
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
///     fn options(self) {}
/// }
/// ```
pub trait Extension<O = ()> {
    /// Stable prerequisite identity, independent of module import names.
    fn id() -> &'static str;

    /// Optional static module metadata. Returning `None` registers no import name.
    fn module() -> Option<&'static Module<O>> {
        None
    }

    /// Construct dormant Rust installation state, once per installation.
    ///
    /// This factory runs during `install` or `async_install`, not `build`. Acquire
    /// resources in `Installation::setup` / `Installation::async_setup`, not
    /// here, so capability and hook-conflict checks happen before setup. Runtime
    /// setup has no context; create JS values only in `init_context`.
    fn installation(_options: &O) -> impl Installation<O> + 'static {}

    /// Extension IDs that must be registered earlier, across all scopes.
    fn required_extensions() -> &'static [&'static str] {
        &[]
    }

    fn options(self) -> O;
}

/// Static JavaScript module metadata. `name` is an import name, not an extension ID.
pub struct Module<O = ()> {
    pub declare: fn(&Declarations) -> Result<()>,
    pub evaluate: for<'js> fn(&Ctx<'js>, &Exports<'js>, &O) -> Result<()>,
    pub name: &'static str,
}
