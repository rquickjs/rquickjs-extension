use rquickjs::{module::ModuleDef, JsLifetime};

use super::ExtensionBuilder;
use crate::wrapper::{IntoModule, ModuleMeta};

/// A group of configured extensions with an optional import prefix.
///
/// A scope affects module names only. It does not isolate globals or userdata.
/// Its extensions are initialized at the scope's insertion point in the parent
/// builder, in their registration order.
///
/// # Example
///
/// ```
/// use rquickjs_extension::{ExtensionBuilder, ExtensionScope};
///
/// let scope = ExtensionScope::new().with_optional_prefix("node:");
/// // Register Node-compatible extensions on this scope, then attach it:
/// let (loader, resolver, initializer) = ExtensionBuilder::new()
///     .with_scope(scope)
///     .build()?;
/// # Ok::<(), rquickjs_extension::BuildError>(())
/// ```
#[derive(Default)]
pub struct ExtensionScope {
    pub(super) builder: ExtensionBuilder,
    pub(super) optional_prefix: Option<&'static str>,
}

impl ExtensionScope {
    pub fn new() -> Self {
        Self::default()
    }

    /// Accept both bare and prefixed names for every module in this scope.
    ///
    /// For example, `node:` lets both `fs` and `node:fs` resolve to the canonical
    /// name `fs`. This applies to all modules in the scope, including those
    /// registered before this call. Named registrations use their overridden name.
    /// An empty prefix adds no names, and another call replaces the prefix.
    /// Import names undergo rquickjs's relative-path normalization before they
    /// are translated to canonical names, including names with dot-leading prefixes.
    #[must_use]
    pub fn with_optional_prefix(mut self, prefix: &'static str) -> Self {
        self.optional_prefix = Some(prefix);
        self
    }

    #[must_use]
    pub fn with_extension<O, M, R>(mut self, extension: M) -> Self
    where
        for<'js> O: JsLifetime<'js> + Clone + Send + Sync + 'static,
        R: ModuleDef + ModuleMeta,
        M: IntoModule<O, R>,
    {
        self.builder.add_extension(extension);
        self
    }

    #[must_use]
    pub fn with_extension_named<O, M, R>(mut self, extension: M, name: &'static str) -> Self
    where
        for<'js> O: JsLifetime<'js> + Clone + Send + Sync + 'static,
        R: ModuleDef + ModuleMeta,
        M: IntoModule<O, R>,
    {
        self.builder.add_extension_named(extension, name);
        self
    }

    pub fn add_extension<O, M, R>(&mut self, extension: M) -> &mut Self
    where
        for<'js> O: JsLifetime<'js> + Clone + Send + Sync + 'static,
        R: ModuleDef + ModuleMeta,
        M: IntoModule<O, R>,
    {
        self.builder.add_extension(extension);
        self
    }

    pub fn add_extension_named<O, M, R>(&mut self, extension: M, name: &'static str) -> &mut Self
    where
        for<'js> O: JsLifetime<'js> + Clone + Send + Sync + 'static,
        R: ModuleDef + ModuleMeta,
        M: IntoModule<O, R>,
    {
        self.builder.add_extension_named(extension, name);
        self
    }
}
