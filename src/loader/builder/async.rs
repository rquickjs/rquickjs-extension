use super::{load_module_func, BuilderBase, ExtensionDefinition, ModuleRegistration};
use crate::{
    module::AsyncModuleDef, registration::AsyncRegistration, AsyncExtension, AsyncExtensions,
    BuildError,
};

/// Build a configured asynchronous extension set with explicit registration order.
///
/// Registration is synchronous and accepts only [`AsyncExtension`] definitions.
#[derive(Default)]
pub struct AsyncExtensionsBuilder {
    base: BuilderBase<AsyncRegistration>,
}

impl AsyncExtensionsBuilder {
    /// Register an asynchronous extension without running its lifecycle callbacks.
    #[must_use]
    pub fn with_extension<M>(mut self, options: M::Options) -> Self
    where
        M: AsyncExtension,
    {
        self.process_extension::<M>(options, None);
        self
    }

    /// Override the JavaScript import name, not the extension ID.
    #[must_use]
    pub fn with_extension_named<M>(mut self, options: M::Options, name: &'static str) -> Self
    where
        M: AsyncExtension,
    {
        self.process_extension::<M>(options, Some(name));
        self
    }

    /// Register an asynchronous extension without running its lifecycle callbacks.
    pub fn add_extension<M>(&mut self, options: M::Options) -> &mut Self
    where
        M: AsyncExtension,
    {
        self.process_extension::<M>(options, None)
    }

    /// Override the JavaScript import name, not the extension ID.
    pub fn add_extension_named<M>(&mut self, options: M::Options, name: &'static str) -> &mut Self
    where
        M: AsyncExtension,
    {
        self.process_extension::<M>(options, Some(name))
    }

    fn process_extension<M>(&mut self, options: M::Options, name: Option<&'static str>) -> &mut Self
    where
        M: AsyncExtension,
    {
        let module = M::module().map(|module| ModuleRegistration {
            name: name.unwrap_or(module.name),
            load: load_module_func::<AsyncModuleDef<M>>,
            optional_prefix: None,
        });
        let registration = AsyncRegistration::new::<M>(options);
        self.base.add_extension(
            ExtensionDefinition {
                required_extensions: M::required_extensions(),
                module,
                id: registration.id,
            },
            registration,
        );
        self
    }

    #[must_use]
    pub fn with_scope(mut self, scope: AsyncExtensionScope) -> Self {
        self.add_scope(scope);
        self
    }

    /// Attach a scope at this point in installation and context setup order.
    pub fn add_scope(&mut self, scope: AsyncExtensionScope) -> &mut Self {
        self.base
            .add_scope(scope.builder.base, scope.optional_prefix);
        self
    }

    /// Validate canonical/prefixed name collisions and required earlier extension IDs.
    pub fn build(self) -> std::result::Result<AsyncExtensions, BuildError> {
        let (base, registrations) = self.base.build()?;
        Ok(AsyncExtensions {
            base,
            registrations,
        })
    }
}

/// An asynchronous naming group, flattened at its insertion point in the parent builder.
///
/// Scopes do not isolate options or installation state. Requirements use extension
/// IDs, never import names or prefixes.
///
/// ```
/// use rquickjs_extension::{AsyncExtensionScope, Extensions};
/// let extensions = Extensions::async_builder()
///     .with_scope(AsyncExtensionScope::new().with_optional_prefix("node:"))
///     .build()?;
/// # Ok::<(), rquickjs_extension::BuildError>(())
/// ```
#[derive(Default)]
pub struct AsyncExtensionScope {
    builder: AsyncExtensionsBuilder,
    optional_prefix: Option<&'static str>,
}

impl AsyncExtensionScope {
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

    /// Register an asynchronous extension without running its lifecycle callbacks.
    #[must_use]
    pub fn with_extension<M>(mut self, options: M::Options) -> Self
    where
        M: AsyncExtension,
    {
        self.builder.add_extension::<M>(options);
        self
    }

    /// Register an asynchronous extension with an overridden JavaScript import name.
    #[must_use]
    pub fn with_extension_named<M>(mut self, options: M::Options, name: &'static str) -> Self
    where
        M: AsyncExtension,
    {
        self.builder.add_extension_named::<M>(options, name);
        self
    }

    /// Register an asynchronous extension without running its lifecycle callbacks.
    pub fn add_extension<M>(&mut self, options: M::Options) -> &mut Self
    where
        M: AsyncExtension,
    {
        self.builder.add_extension::<M>(options);
        self
    }

    /// Register an asynchronous extension with an overridden JavaScript import name.
    pub fn add_extension_named<M>(&mut self, options: M::Options, name: &'static str) -> &mut Self
    where
        M: AsyncExtension,
    {
        self.builder.add_extension_named::<M>(options, name);
        self
    }
}
