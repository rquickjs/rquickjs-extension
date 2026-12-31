use super::ExtensionBuilder;
#[cfg(feature = "futures")]
use crate::AsyncExtension;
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
    pub fn with_extension<M>(mut self, options: M::Options) -> Self
    where
        M: Extension,
    {
        self.builder.add_extension::<M>(options);
        self
    }

    #[must_use]
    pub fn with_extension_named<M>(mut self, options: M::Options, name: &'static str) -> Self
    where
        M: Extension,
    {
        self.builder.add_extension_named::<M>(options, name);
        self
    }

    pub fn add_extension<M>(&mut self, options: M::Options) -> &mut Self
    where
        M: Extension,
    {
        self.builder.add_extension::<M>(options);
        self
    }

    pub fn add_extension_named<M>(&mut self, options: M::Options, name: &'static str) -> &mut Self
    where
        M: Extension,
    {
        self.builder.add_extension_named::<M>(options, name);
        self
    }

    /// Register an asynchronous extension without running its lifecycle callbacks.
    #[cfg(feature = "futures")]
    #[must_use]
    pub fn with_async_extension<M>(mut self, options: M::Options) -> Self
    where
        M: AsyncExtension,
    {
        self.builder.add_async_extension::<M>(options);
        self
    }

    /// Register an asynchronous extension with an overridden JavaScript import name.
    #[cfg(feature = "futures")]
    #[must_use]
    pub fn with_async_extension_named<M>(mut self, options: M::Options, name: &'static str) -> Self
    where
        M: AsyncExtension,
    {
        self.builder.add_async_extension_named::<M>(options, name);
        self
    }

    /// Register an asynchronous extension without running its lifecycle callbacks.
    #[cfg(feature = "futures")]
    pub fn add_async_extension<M>(&mut self, options: M::Options) -> &mut Self
    where
        M: AsyncExtension,
    {
        self.builder.add_async_extension::<M>(options);
        self
    }

    /// Register an asynchronous extension with an overridden JavaScript import name.
    #[cfg(feature = "futures")]
    pub fn add_async_extension_named<M>(
        &mut self,
        options: M::Options,
        name: &'static str,
    ) -> &mut Self
    where
        M: AsyncExtension,
    {
        self.builder.add_async_extension_named::<M>(options, name);
        self
    }
}
