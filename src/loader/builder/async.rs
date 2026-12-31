use super::{load_module_func, BuilderBase, ExtensionDefinition, ModuleRegistration};
use crate::{
    module::AsyncModuleDef, registration::AsyncRegistration, AsyncExtension, AsyncExtensions,
    BuildError,
};

/// Registers and configures extensions implementing [`AsyncExtension`].
///
/// Create with [`AsyncExtensions::builder`](crate::AsyncExtensions::builder).
#[derive(Default)]
pub struct AsyncExtensionsBuilder {
    base: BuilderBase<AsyncRegistration>,
}

impl AsyncExtensionsBuilder {
    /// Register an extension with its options.
    #[must_use]
    pub fn with_extension<M>(mut self, options: M::Options) -> Self
    where
        M: AsyncExtension,
    {
        self.process_extension::<M>(options, None);
        self
    }

    /// Register an extension under a different import name.
    #[must_use]
    pub fn with_extension_named<M>(mut self, options: M::Options, name: &'static str) -> Self
    where
        M: AsyncExtension,
    {
        self.process_extension::<M>(options, Some(name));
        self
    }

    /// Register an extension with its options.
    pub fn add_extension<M>(&mut self, options: M::Options) -> &mut Self
    where
        M: AsyncExtension,
    {
        self.process_extension::<M>(options, None)
    }

    /// Register an extension under a different import name.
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

    /// Add the scope's extensions at this position in registration order.
    #[must_use]
    pub fn with_scope(mut self, scope: AsyncExtensionScope) -> Self {
        self.add_scope(scope);
        self
    }

    /// Add the scope's extensions at this position in registration order.
    pub fn add_scope(&mut self, scope: AsyncExtensionScope) -> &mut Self {
        self.base
            .add_scope(scope.builder.base, scope.optional_prefix);
        self
    }

    /// Build the extension set, rejecting duplicate import names or missing earlier requirements.
    pub fn build(self) -> std::result::Result<AsyncExtensions, BuildError> {
        let (base, registrations) = self.base.build()?;
        Ok(AsyncExtensions {
            base,
            registrations,
        })
    }
}

/// Groups async extensions under an optional import prefix.
///
/// A scope changes import names, not globals or options.
///
/// ```
/// use rquickjs_extension::{AsyncExtensionScope, AsyncExtensions};
/// let extensions = AsyncExtensions::builder()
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
    /// Create an empty scope.
    pub fn new() -> Self {
        Self::default()
    }

    /// Accept both bare and prefixed imports for every module in this scope.
    ///
    /// Both names resolve to the same module instance within a context.
    /// Applies to renamed modules too; another call replaces the prefix.
    #[must_use]
    pub fn with_optional_prefix(mut self, prefix: &'static str) -> Self {
        self.optional_prefix = Some(prefix);
        self
    }

    /// Register an extension with its options.
    #[must_use]
    pub fn with_extension<M>(mut self, options: M::Options) -> Self
    where
        M: AsyncExtension,
    {
        self.builder.add_extension::<M>(options);
        self
    }

    /// Register an extension under a different import name.
    #[must_use]
    pub fn with_extension_named<M>(mut self, options: M::Options, name: &'static str) -> Self
    where
        M: AsyncExtension,
    {
        self.builder.add_extension_named::<M>(options, name);
        self
    }

    /// Register an extension with its options.
    pub fn add_extension<M>(&mut self, options: M::Options) -> &mut Self
    where
        M: AsyncExtension,
    {
        self.builder.add_extension::<M>(options);
        self
    }

    /// Register an extension under a different import name.
    pub fn add_extension_named<M>(&mut self, options: M::Options, name: &'static str) -> &mut Self
    where
        M: AsyncExtension,
    {
        self.builder.add_extension_named::<M>(options, name);
        self
    }
}
