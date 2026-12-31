use std::collections::{hash_map::Entry, HashMap, HashSet};

use rquickjs::{
    module::{Module as JsModule, ModuleDef},
    Ctx, Result,
};

use crate::{
    loader::{ExtensionsBase, ModuleLoadFn, ModuleLoader, ModuleResolver},
    BuildError,
};

#[cfg(feature = "futures")]
pub use self::r#async::{AsyncExtensionScope, AsyncExtensionsBuilder};
pub use self::sync::{ExtensionScope, ExtensionsBuilder};

#[cfg(feature = "futures")]
mod r#async;
mod sync;

struct ModuleRegistration {
    name: &'static str,
    load: ModuleLoadFn,
    optional_prefix: Option<&'static str>,
}

struct ExtensionDefinition {
    required_extensions: &'static [&'static str],
    module: Option<ModuleRegistration>,
    id: &'static str,
}

struct BuilderBase<T> {
    definitions: Vec<ExtensionDefinition>,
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
    fn add_extension(&mut self, definition: ExtensionDefinition, registration: T) {
        self.definitions.push(definition);
        self.registrations.push(registration);
    }

    fn add_scope(&mut self, scope: Self, optional_prefix: Option<&'static str>) {
        self.registrations.extend(scope.registrations);
        self.definitions
            .extend(scope.definitions.into_iter().map(|mut definition| {
                if let Some(module) = &mut definition.module {
                    module.optional_prefix = optional_prefix;
                }
                definition
            }));
    }

    fn build(
        self,
    ) -> std::result::Result<(ExtensionsBase<ModuleResolver, ModuleLoader>, Vec<T>), BuildError>
    {
        let mut modules = HashMap::new();
        let mut names = HashMap::new();
        let mut extension_ids = HashSet::with_capacity(self.definitions.len());
        for definition in self.definitions {
            for &required in definition.required_extensions {
                if !extension_ids.contains(required) {
                    return Err(BuildError::MissingRequiredExtension {
                        extension_id: definition.id,
                        required_extension_id: required,
                    });
                }
            }
            if let Some(module) = definition.module {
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
            extension_ids.insert(definition.id);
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
