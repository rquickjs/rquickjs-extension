use super::{load_module_func, BuilderBase, ExtensionDefinition, ModuleRegistration};
use crate::{module::ModuleDef, registration::SyncRegistration, BuildError, Extension, Extensions};

/// Build a configured synchronous extension set with explicit registration order.
///
/// Use [`Extensions::builder`] for synchronous extensions and
/// `Extensions::async_builder()` for asynchronous extensions. Both builders expose
/// the same registration methods, but accept only their corresponding trait.
///
/// An async-only extension cannot be registered in a synchronous builder:
/// ```compile_fail
/// use rquickjs_extension::{AsyncExtension, Extensions};
/// struct AsyncOnly;
/// impl AsyncExtension for AsyncOnly {
///     type Options = ();
///     fn id() -> &'static str { "async-only" }
/// }
/// Extensions::builder().with_extension::<AsyncOnly>(());
/// ```
///
/// Asynchronous scopes cannot be attached to a synchronous builder:
/// ```compile_fail
/// use rquickjs_extension::{AsyncExtensionScope, Extensions};
/// Extensions::builder().with_scope(AsyncExtensionScope::new());
/// ```
#[derive(Default)]
pub struct ExtensionsBuilder {
    base: BuilderBase<SyncRegistration>,
}

impl ExtensionsBuilder {
    #[must_use]
    pub fn with_extension<M>(mut self, options: M::Options) -> Self
    where
        M: Extension,
    {
        self.process_extension::<M>(options, None);
        self
    }

    /// Override the JavaScript import name, not the extension ID.
    #[must_use]
    pub fn with_extension_named<M>(mut self, options: M::Options, name: &'static str) -> Self
    where
        M: Extension,
    {
        self.process_extension::<M>(options, Some(name));
        self
    }

    pub fn add_extension<M>(&mut self, options: M::Options) -> &mut Self
    where
        M: Extension,
    {
        self.process_extension::<M>(options, None)
    }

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

    #[must_use]
    pub fn with_scope(mut self, scope: ExtensionScope) -> Self {
        self.add_scope(scope);
        self
    }

    /// Attach a scope at this point in installation and context setup order.
    pub fn add_scope(&mut self, scope: ExtensionScope) -> &mut Self {
        self.base
            .add_scope(scope.builder.base, scope.optional_prefix);
        self
    }

    /// Validate canonical/prefixed name collisions and required earlier extension IDs.
    pub fn build(self) -> std::result::Result<Extensions, BuildError> {
        let (base, registrations) = self.base.build()?;
        Ok(Extensions {
            base,
            registrations,
        })
    }
}

/// A synchronous naming group, flattened at its insertion point in the parent builder.
///
/// Scopes do not isolate options or installation state. Requirements use extension
/// IDs, never import names or prefixes.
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
}
