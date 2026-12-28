use std::collections::{hash_map::Entry, HashMap};

use rquickjs::{
    module::{Module, ModuleDef},
    Ctx, JsLifetime, Object, Result,
};

pub use self::error::BuildError;
pub use self::global::GlobalInitializer;
pub use self::loader::ModuleLoader;
pub use self::resolver::ModuleResolver;
pub use self::scope::ExtensionScope;
use crate::wrapper::{IntoModule, ModuleMeta};

mod error;
mod global;
#[allow(clippy::module_inception)]
mod loader;
mod resolver;
mod scope;

type GlobalLoadFn = Box<dyn for<'js> Fn(&Ctx<'js>, &Object<'js>) -> Result<()> + Send + Sync>;
type ModuleLoadFn = for<'js> fn(Ctx<'js>, Vec<u8>) -> Result<Module<'js>>;

struct ModuleRegistration {
    name: &'static str,
    load: ModuleLoadFn,
    optional_prefix: Option<&'static str>,
}

fn load_module_func<D: ModuleDef>(ctx: Ctx<'_>, name: Vec<u8>) -> Result<Module<'_>> {
    Module::declare_def::<D, _>(ctx, name)
}

/// Builder to create a [`ModuleLoader`], [`ModuleResolver`] and [`GlobalInitializer`].
///
/// Extension options must implement [`Clone`]; each context receives a clone when
/// initialized, allowing the global initializer to be reused across contexts.
///
/// # Example
/// ```rust
/// use rquickjs_extension::{Extension, ModuleImpl};
///
/// struct MyExtension;
///
/// impl Extension for MyExtension {
///     type Implementation = ModuleImpl<()>;
///
///     fn implementation() -> &'static Self::Implementation {
///         &ModuleImpl {
///             declare: |decl| {
///                 decl.declare("hello")?;
///                 Ok(())
///             },
///             evaluate: |ctx, exports, options| {
///                 exports.export("hello", "world".to_string())?;
///                 Ok(())
///             },
///             name: "my-module",
///         }
///     }
///
///     fn options(self) -> () {}
/// }
///
/// ```
#[derive(Default)]
pub struct ExtensionBuilder {
    modules: Vec<ModuleRegistration>,
    globals: Vec<GlobalLoadFn>,
}

impl ExtensionBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with_extension<O, M, R>(mut self, extension: M) -> Self
    where
        for<'js> O: JsLifetime<'js> + Clone + Send + Sync + 'static,
        R: ModuleDef + ModuleMeta,
        M: IntoModule<O, R>,
    {
        self.process_extension(extension, None);
        self
    }

    #[must_use]
    pub fn with_extension_named<O, M, R>(mut self, extension: M, name: &'static str) -> Self
    where
        for<'js> O: JsLifetime<'js> + Clone + Send + Sync + 'static,
        R: ModuleDef + ModuleMeta,
        M: IntoModule<O, R>,
    {
        self.process_extension(extension, Some(name));
        self
    }

    pub fn add_extension<O, M, R>(&mut self, extension: M) -> &mut Self
    where
        for<'js> O: JsLifetime<'js> + Clone + Send + Sync + 'static,
        R: ModuleDef + ModuleMeta,
        M: IntoModule<O, R>,
    {
        self.process_extension(extension, None)
    }

    pub fn add_extension_named<O, M, R>(&mut self, extension: M, name: &'static str) -> &mut Self
    where
        for<'js> O: JsLifetime<'js> + Clone + Send + Sync + 'static,
        R: ModuleDef + ModuleMeta,
        M: IntoModule<O, R>,
    {
        self.process_extension(extension, Some(name))
    }

    /// Attach a scope at this point in the initialization order.
    #[must_use]
    pub fn with_scope(mut self, scope: ExtensionScope) -> Self {
        self.add_scope(scope);
        self
    }

    /// Attach a scope at this point in the initialization order.
    pub fn add_scope(&mut self, scope: ExtensionScope) -> &mut Self {
        let ExtensionScope {
            builder,
            optional_prefix,
        } = scope;
        self.modules
            .extend(builder.modules.into_iter().map(|mut module| {
                module.optional_prefix = optional_prefix;
                module
            }));
        self.globals.extend(builder.globals);
        self
    }

    fn process_extension<O, M, R>(&mut self, extension: M, name: Option<&'static str>) -> &mut Self
    where
        for<'js> O: JsLifetime<'js> + Clone + Send + Sync + 'static,
        R: ModuleDef + ModuleMeta,
        M: IntoModule<O, R>,
    {
        let o = extension.options();

        // Create a new closure that explicitly captures 'js lifetime
        let globals_fn = move |ctx: &Ctx<'_>, globals: &Object<'_>| {
            let options = o.clone();
            M::globals(globals, &options)?;
            ctx.store_userdata(options)?;
            Ok(())
        };

        // Box the closure with explicit lifetime bounds
        let boxed_globals: GlobalLoadFn = Box::new(globals_fn);

        if R::is_module() {
            let name = name.unwrap_or(R::name());
            self.modules.push(ModuleRegistration {
                name,
                load: load_module_func::<R>,
                optional_prefix: None,
            });
        }

        self.globals.push(boxed_globals);
        self
    }

    /// Build the loader, resolver, and reusable context initializer.
    ///
    /// # Errors
    ///
    /// Returns [`BuildError::DuplicateName`] if a canonical module name or a name
    /// introduced by an optional prefix conflicts with another registration.
    pub fn build(
        self,
    ) -> std::result::Result<(ModuleLoader, ModuleResolver, GlobalInitializer), BuildError> {
        let mut modules = HashMap::new();
        let mut names = HashMap::new();
        for module in self.modules {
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

        Ok((
            ModuleLoader::new(modules),
            ModuleResolver::new(names),
            GlobalInitializer::new(self.globals),
        ))
    }
}
