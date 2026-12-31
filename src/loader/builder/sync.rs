use super::{load_module_func, BuilderBase, ExtensionDefinition, ModuleRegistration};
use crate::{module::ModuleDef, registration::SyncRegistration, BuildError, Extension, Extensions};

/// Registers and configures extensions implementing [`Extension`].
///
/// Create with [`Extensions::builder`].
#[derive(Default)]
pub struct ExtensionsBuilder {
    base: BuilderBase<SyncRegistration>,
}

impl ExtensionsBuilder {
    /// Register an extension with its options.
    #[must_use]
    pub fn with_extension<M>(mut self, options: M::Options) -> Self
    where
        M: Extension,
    {
        self.process_extension::<M>(options, None);
        self
    }

    /// Register an extension under a different import name.
    #[must_use]
    pub fn with_extension_named<M>(mut self, options: M::Options, name: &'static str) -> Self
    where
        M: Extension,
    {
        self.process_extension::<M>(options, Some(name));
        self
    }

    /// Register an extension with its options.
    pub fn add_extension<M>(&mut self, options: M::Options) -> &mut Self
    where
        M: Extension,
    {
        self.process_extension::<M>(options, None)
    }

    /// Register an extension under a different import name.
    pub fn add_extension_named<M>(&mut self, options: M::Options, name: &'static str) -> &mut Self
    where
        M: Extension,
    {
        self.process_extension::<M>(options, Some(name))
    }

    fn process_extension<M>(&mut self, options: M::Options, name: Option<&'static str>) -> &mut Self
    where
        M: Extension,
    {
        let module = M::module().map(|module| ModuleRegistration {
            name: name.unwrap_or(module.name),
            load: load_module_func::<ModuleDef<M>>,
            optional_prefix: None,
        });
        let registration = SyncRegistration::new::<M>(options);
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
    pub fn with_scope(mut self, scope: ExtensionScope) -> Self {
        self.add_scope(scope);
        self
    }

    /// Add the scope's extensions at this position in registration order.
    pub fn add_scope(&mut self, scope: ExtensionScope) -> &mut Self {
        self.base
            .add_scope(scope.builder.base, scope.optional_prefix);
        self
    }

    /// Build the extension set, rejecting duplicate import names or missing earlier requirements.
    pub fn build(self) -> std::result::Result<Extensions, BuildError> {
        let (base, registrations) = self.base.build()?;
        Ok(Extensions {
            base,
            registrations,
        })
    }
}

/// Groups extensions under an optional import prefix.
///
/// A scope changes import names, not globals or options.
///
/// ```
/// use rquickjs_extension::{Extensions, ExtensionScope};
/// let extensions = Extensions::builder()
///     .with_scope(ExtensionScope::new().with_optional_prefix("node:"))
///     .build()?;
/// # Ok::<(), rquickjs_extension::BuildError>(())
/// ```
#[derive(Default)]
pub struct ExtensionScope {
    builder: ExtensionsBuilder,
    optional_prefix: Option<&'static str>,
}

impl ExtensionScope {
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
        M: Extension,
    {
        self.builder.add_extension::<M>(options);
        self
    }

    /// Register an extension under a different import name.
    #[must_use]
    pub fn with_extension_named<M>(mut self, options: M::Options, name: &'static str) -> Self
    where
        M: Extension,
    {
        self.builder.add_extension_named::<M>(options, name);
        self
    }

    /// Register an extension with its options.
    pub fn add_extension<M>(&mut self, options: M::Options) -> &mut Self
    where
        M: Extension,
    {
        self.builder.add_extension::<M>(options);
        self
    }

    /// Register an extension under a different import name.
    pub fn add_extension_named<M>(&mut self, options: M::Options, name: &'static str) -> &mut Self
    where
        M: Extension,
    {
        self.builder.add_extension_named::<M>(options, name);
        self
    }
}
