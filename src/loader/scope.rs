use rquickjs::JsLifetime;

use super::ExtensionBuilder;
use crate::Extension;

/// A naming group, flattened at its insertion point in the parent builder.
///
/// Scopes do not isolate options or installation state. Requirements use extension
/// IDs, never import names or prefixes.
///
/// ```
/// use rquickjs_extension::{ExtensionBuilder, ExtensionScope};
/// let extensions = ExtensionBuilder::new()
///     .with_scope(ExtensionScope::new().with_optional_prefix("node:"))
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

    /// Accept both bare and prefixed imports for every module in this scope.
    ///
    /// This applies to overridden import names and to registrations preceding
    /// this call. An empty prefix adds no names; another call replaces it.
    /// Relative imports follow rquickjs normalization before canonicalization.
    #[must_use]
    pub fn with_optional_prefix(mut self, prefix: &'static str) -> Self {
        self.optional_prefix = Some(prefix);
        self
    }

    #[must_use]
    pub fn with_extension<O, M>(mut self, extension: M) -> Self
    where
        for<'js> O: JsLifetime<'js> + Clone + Send + Sync + 'static,
        M: Extension<O>,
    {
        self.builder.add_extension(extension);
        self
    }

    #[must_use]
    pub fn with_extension_named<O, M>(mut self, extension: M, name: &'static str) -> Self
    where
        for<'js> O: JsLifetime<'js> + Clone + Send + Sync + 'static,
        M: Extension<O>,
    {
        self.builder.add_extension_named(extension, name);
        self
    }

    pub fn add_extension<O, M>(&mut self, extension: M) -> &mut Self
    where
        for<'js> O: JsLifetime<'js> + Clone + Send + Sync + 'static,
        M: Extension<O>,
    {
        self.builder.add_extension(extension);
        self
    }

    pub fn add_extension_named<O, M>(&mut self, extension: M, name: &'static str) -> &mut Self
    where
        for<'js> O: JsLifetime<'js> + Clone + Send + Sync + 'static,
        M: Extension<O>,
    {
        self.builder.add_extension_named(extension, name);
        self
    }
}
