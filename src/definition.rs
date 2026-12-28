use rquickjs::{
    module::{Declarations, Exports},
    Ctx, Object, Result,
};

/// A trait for defining an extension with options.
///
/// Options registered with [`ExtensionBuilder`](crate::ExtensionBuilder) must
/// implement [`Clone`] so the same initializer can install them in multiple contexts.
///
/// # Example
///
/// ```
/// use rquickjs::{Ctx, JsLifetime, Object, Result};
/// use rquickjs_extension::{Extension, ModuleImpl};
///
/// #[derive(Clone, JsLifetime, Debug)]
/// struct MyExtensionOptions {
///     user: String,
/// }
///
/// struct MyExtension {
///     options: MyExtensionOptions,
/// }
///
/// impl MyExtension {
///     pub fn new<T: Into<String>>(user: T) -> Self {
///         Self {
///             options: MyExtensionOptions {
///                 user: user.into(),
///             },
///         }
///     }
/// }
///
/// impl Extension<MyExtensionOptions> for MyExtension {
///     type Implementation = ModuleImpl<MyExtensionOptions>;
///
///     fn id() -> &'static str {
///         "my-extension"
///     }
///
///     fn implementation() -> &'static Self::Implementation {
///         &ModuleImpl {
///             declare: |decl| {
///                 decl.declare("user")?;
///                 Ok(())
///             },
///             evaluate: |ctx, exports, options| {
///                 exports.export("user", options.user.clone())?;
///                 Ok(())
///             },
///             name: "my-module",
///         }
///     }
///
///     fn options(self) -> MyExtensionOptions {
///         self.options
///     }
///
///     fn globals(globals: &Object<'_>, options: &MyExtensionOptions) -> Result<()> {
///         globals.set("user", options.user.clone())?;
///         Ok(())
///     }
/// }
/// ```
pub trait Extension<O = ()> {
    type Implementation: ExtensionType<O>;

    /// Stable extension identity used to resolve requirements.
    ///
    /// This is independent of module import names, registration renames, and
    /// optional prefixes.
    fn id() -> &'static str;

    /// Initialize globals using the supplied context-specific options.
    ///
    /// These options are stored in context userdata after this callback
    /// succeeds.
    fn globals(_globals: &Object<'_>, _options: &O) -> Result<()> {
        Ok(())
    }

    /// Extension identities that must be registered before this extension.
    fn required_extensions() -> &'static [&'static str] {
        &[]
    }

    fn implementation() -> &'static Self::Implementation;

    fn options(self) -> O;
}

/// Marker trait for implementation types
pub trait ExtensionType<T> {}

/// Implementation type when you only need to define globals
pub struct GlobalsOnly;
impl<T> ExtensionType<T> for GlobalsOnly {}

/// Implementation type when you need to define a module and
/// optionally globals.
pub struct ModuleImpl<O = ()> {
    pub declare: fn(&Declarations) -> Result<()>,
    pub evaluate: for<'js> fn(&Ctx<'js>, &Exports<'js>, &O) -> Result<()>,
    pub name: &'static str,
}
impl<T> ExtensionType<T> for ModuleImpl<T> {}
