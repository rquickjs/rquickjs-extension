use std::collections::{hash_map::Entry, HashMap, HashSet};

use rquickjs::{
    loader::{Loader, Resolver},
    module::{Module as JsModule, ModuleDef},
    Ctx, JsLifetime, Result,
};

pub use self::error::BuildError;
pub use self::loader::ModuleLoader;
pub use self::resolver::ModuleResolver;
pub use self::scope::ExtensionScope;
use crate::{installation::InstallationRegistration, wrapper::ModuleDefWrapper, Extension};

mod error;
#[allow(clippy::module_inception)]
mod loader;
mod resolver;
mod scope;

type ModuleLoadFn = for<'js> fn(Ctx<'js>, Vec<u8>) -> Result<JsModule<'js>>;

struct ModuleRegistration {
    name: &'static str,
    load: ModuleLoadFn,
    optional_prefix: Option<&'static str>,
}

struct ExtensionRegistration {
    required_extensions: &'static [&'static str],
    module: Option<ModuleRegistration>,
    installation: InstallationRegistration,
}

fn load_module_func<D: ModuleDef>(ctx: Ctx<'_>, name: Vec<u8>) -> Result<JsModule<'_>> {
    JsModule::declare_def::<D, _>(ctx, name)
}

/// Validated definitions, ready to install into one host-supplied runtime.
///
/// Installation state is not created until `install` or `async_install` is called.
/// Context initialization and explicit shutdown belong to the returned owner.
#[must_use = "extension definitions must be installed into a runtime"]
pub struct Extensions<R = ModuleResolver, L = ModuleLoader> {
    pub(crate) resolver: R,
    pub(crate) loader: L,
    pub(crate) registrations: Vec<InstallationRegistration>,
}

impl<R, L> Extensions<R, L> {
    /// Append a fallback resolver/loader pair after native extension resolution.
    pub fn with_loader<R2, L2>(self, resolver: R2, loader: L2) -> Extensions<(R, R2), (L, L2)>
    where
        R2: Resolver,
        L2: Loader,
    {
        Extensions {
            resolver: (self.resolver, resolver),
            loader: (self.loader, loader),
            registrations: self.registrations,
        }
    }
}

/// Build a configured extension set with explicit registration order.
#[derive(Default)]
pub struct ExtensionBuilder {
    registrations: Vec<ExtensionRegistration>,
}

impl ExtensionBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with_extension<O, M>(mut self, extension: M) -> Self
    where
        for<'js> O: JsLifetime<'js> + Clone + Send + Sync + 'static,
        M: Extension<O>,
    {
        self.process_extension(extension, None);
        self
    }

    /// Override the JavaScript import name, not the extension ID.
    #[must_use]
    pub fn with_extension_named<O, M>(mut self, extension: M, name: &'static str) -> Self
    where
        for<'js> O: JsLifetime<'js> + Clone + Send + Sync + 'static,
        M: Extension<O>,
    {
        self.process_extension(extension, Some(name));
        self
    }

    pub fn add_extension<O, M>(&mut self, extension: M) -> &mut Self
    where
        for<'js> O: JsLifetime<'js> + Clone + Send + Sync + 'static,
        M: Extension<O>,
    {
        self.process_extension(extension, None)
    }

    pub fn add_extension_named<O, M>(&mut self, extension: M, name: &'static str) -> &mut Self
    where
        for<'js> O: JsLifetime<'js> + Clone + Send + Sync + 'static,
        M: Extension<O>,
    {
        self.process_extension(extension, Some(name))
    }

    #[must_use]
    pub fn with_scope(mut self, scope: ExtensionScope) -> Self {
        self.add_scope(scope);
        self
    }

    /// Attach a scope at this point in installation and context setup order.
    pub fn add_scope(&mut self, scope: ExtensionScope) -> &mut Self {
        let ExtensionScope {
            builder,
            optional_prefix,
        } = scope;
        self.registrations
            .extend(builder.registrations.into_iter().map(|mut registration| {
                if let Some(module) = &mut registration.module {
                    module.optional_prefix = optional_prefix;
                }
                registration
            }));
        self
    }

    fn process_extension<O, M>(&mut self, extension: M, name: Option<&'static str>) -> &mut Self
    where
        for<'js> O: JsLifetime<'js> + Clone + Send + Sync + 'static,
        M: Extension<O>,
    {
        let module = M::module().map(|module| ModuleRegistration {
            name: name.unwrap_or(module.name),
            load: load_module_func::<ModuleDefWrapper<M, O>>,
            optional_prefix: None,
        });
        self.registrations.push(ExtensionRegistration {
            required_extensions: M::required_extensions(),
            module,
            installation: InstallationRegistration::new::<M, O>(extension.options()),
        });
        self
    }

    /// Validate canonical/prefixed name collisions and required earlier extension IDs.
    pub fn build(self) -> std::result::Result<Extensions, BuildError> {
        let mut modules = HashMap::new();
        let mut names = HashMap::new();
        let mut extension_ids = HashSet::with_capacity(self.registrations.len());
        let mut registrations = Vec::with_capacity(self.registrations.len());
        for registration in self.registrations {
            for &required in registration.required_extensions {
                if !extension_ids.contains(required) {
                    return Err(BuildError::MissingRequiredExtension {
                        extension_id: registration.installation.id,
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
            extension_ids.insert(registration.installation.id);
            registrations.push(registration.installation);
        }

        Ok(Extensions {
            loader: ModuleLoader::new(modules),
            resolver: ModuleResolver::new(names),
            registrations,
        })
    }
}
