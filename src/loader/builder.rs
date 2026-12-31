use std::collections::{hash_map::Entry, HashMap, HashSet};

use rquickjs::{
    module::{Module as JsModule, ModuleDef},
    Ctx, Result,
};

#[cfg(feature = "futures")]
use crate::{
    lifecycle::AsyncRegistration, wrapper::AsyncModuleDefWrapper, AsyncExtension,
    AsyncExtensionScope, AsyncExtensions,
};
use crate::{
    lifecycle::SyncRegistration,
    loader::{ExtensionsBase, ModuleLoadFn, ModuleLoader, ModuleResolver},
    wrapper::ModuleDefWrapper,
    BuildError, Extension, ExtensionScope, Extensions,
};

struct ModuleRegistration {
    name: &'static str,
    load: ModuleLoadFn,
    optional_prefix: Option<&'static str>,
}

struct ExtensionRegistration {
    required_extensions: &'static [&'static str],
    module: Option<ModuleRegistration>,
    id: &'static str,
}

struct BuilderBase<T> {
    definitions: Vec<ExtensionRegistration>,
    registrations: Vec<T>,
}

impl<T> Default for BuilderBase<T> {
    fn default() -> Self {
        Self {
            definitions: Vec::new(),
            registrations: Vec::new(),
        }
    }
}

impl<T> BuilderBase<T> {
    fn add_extension(&mut self, definition: ExtensionRegistration, registration: T) {
        self.definitions.push(definition);
        self.registrations.push(registration);
    }

    fn add_scope(&mut self, scope: Self, optional_prefix: Option<&'static str>) {
        self.registrations.extend(scope.registrations);
        self.definitions
            .extend(scope.definitions.into_iter().map(|mut registration| {
                if let Some(module) = &mut registration.module {
                    module.optional_prefix = optional_prefix;
                }
                registration
            }));
    }

    fn build(
        self,
    ) -> std::result::Result<(ExtensionsBase<ModuleResolver, ModuleLoader>, Vec<T>), BuildError>
    {
        let mut modules = HashMap::new();
        let mut names = HashMap::new();
        let mut extension_ids = HashSet::with_capacity(self.definitions.len());
        for registration in self.definitions {
            for &required in registration.required_extensions {
                if !extension_ids.contains(required) {
                    return Err(BuildError::MissingRequiredExtension {
                        extension_id: registration.id,
                        required_extension_id: required,
                    });
                }
            }
            if let Some(module) = registration.module {
                let prefixed = module
                    .optional_prefix
                    .filter(|prefix| !prefix.is_empty())
                    .map(|prefix| format!("{prefix}{}", module.name));
                for name in std::iter::once(module.name.to_string()).chain(prefixed) {
                    match names.entry(name) {
                        Entry::Vacant(entry) => {
                            entry.insert(module.name);
                        }
                        Entry::Occupied(entry) => {
                            return Err(BuildError::DuplicateName {
                                name: entry.key().clone(),
                            });
                        }
                    }
                }
                modules.insert(module.name, module.load);
            }
            extension_ids.insert(registration.id);
        }

        Ok((
            ExtensionsBase {
                loader: ModuleLoader::new(modules),
                resolver: ModuleResolver::new(names),
            },
            self.registrations,
        ))
    }
}

fn load_module_func<D: ModuleDef>(ctx: Ctx<'_>, name: Vec<u8>) -> Result<JsModule<'_>> {
    JsModule::declare_def::<D, _>(ctx, name)
}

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
            load: load_module_func::<ModuleDefWrapper<M>>,
            optional_prefix: None,
        });
        let registration = SyncRegistration::new::<M>(options);
        self.base.add_extension(
            ExtensionRegistration {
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

/// Build a configured asynchronous extension set with explicit registration order.
///
/// Registration is synchronous and accepts only [`AsyncExtension`] definitions.
#[cfg(feature = "futures")]
#[derive(Default)]
pub struct AsyncExtensionsBuilder {
    base: BuilderBase<AsyncRegistration>,
}

#[cfg(feature = "futures")]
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
            load: load_module_func::<AsyncModuleDefWrapper<M>>,
            optional_prefix: None,
        });
        let registration = AsyncRegistration::new::<M>(options);
        self.base.add_extension(
            ExtensionRegistration {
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
