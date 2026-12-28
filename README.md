# rquickjs extension

[![github](https://img.shields.io/badge/github-rquickjs/rquickjs-extension.svg?style=for-the-badge&logo=github)](https://github.com/rquickjs/rquickjs-extension)
[![crates](https://img.shields.io/crates/v/rquickjs-extension.svg?style=for-the-badge&color=fc8d62&logo=rust)](https://crates.io/crates/rquickjs-extension)

Configurable JavaScript modules and globals for [rquickjs](https://github.com/DelSkayn/rquickjs).

## Creating an extension

Implement `Extension` with `ModuleImpl` for an importable module and an optional `globals()` callback:

```rust
use rquickjs::{JsLifetime, Object, Result};
use rquickjs_extension::{Extension, ModuleImpl};

#[derive(Clone, JsLifetime)]
struct UserOptions {
    user: String,
}

struct UserExtension(UserOptions);

impl Extension<UserOptions> for UserExtension {
    type Implementation = ModuleImpl<UserOptions>;

    fn id() -> &'static str {
        "user"
    }

    fn implementation() -> &'static Self::Implementation {
        &ModuleImpl {
            name: "user",
            declare: |decl| {
                decl.declare("user")?;
                Ok(())
            },
            evaluate: |_, exports, options| {
                exports.export("user", options.user.clone())?;
                Ok(())
            },
        }
    }

    fn options(self) -> UserOptions {
        self.0
    }

    fn globals(globals: &Object<'_>, options: &UserOptions) -> Result<()> {
        globals.set("global_user", options.user.clone())
    }
}
```

This exposes `import { user } from "user"` and `globalThis.global_user`.

## Using extensions

Register the loader once per runtime and initialize each context before running JavaScript:

```rust
use rquickjs::{Context, Runtime};
use rquickjs_extension::ExtensionBuilder;

let (loader, resolver, initializer) = ExtensionBuilder::new()
    .with_extension(UserExtension(UserOptions { user: "alice".into() }))
    .build()?;
let runtime = Runtime::new()?;
runtime.set_loader(resolver, loader);
let context = Context::full(&runtime)?;
context.with(|ctx| initializer.init(&ctx))?;
```

The initializer is reusable across contexts. Each call clones options into context-local userdata; `Arc` fields remain shared. Async runtimes use the same registration and initialization pattern with `AsyncRuntime` and `AsyncContext`.

### Options constraints

**Options are keyed by their Rust type.** Use a distinct options type for each configured extension, across all scopes. Registering the same type more than once overwrites its options in that context. Different configurations of the same extension under separate module names are therefore not supported safely.

Globals callbacks receive options directly; those options enter userdata only after the callback succeeds. Initialize all extensions before importing modules or running user code. Initialization follows registration order, is not guaranteed to be idempotent, and can leave a context partially initialized on failure.

## Required extensions

Every extension declares a stable `Extension::id()`, independent of its module import name. List required identities in its implementation:

```rust
fn required_extensions() -> &'static [&'static str] {
    &["buffer", "stream-web"]
}
```

## Scoped names

Apply an optional prefix to a group without affecting other registrations:

```rust
use rquickjs_extension::ExtensionScope;

let scope = ExtensionScope::new()
    .with_optional_prefix("app:")
    .with_extension(UserExtension(UserOptions { user: "alice".into() }));
let (loader, resolver, initializer) = ExtensionBuilder::new()
    .with_scope(scope)
    .build()?;
```

Both `user` and `app:user` resolve to the same module instance within a context. Use `node:` for a group of Node-compatible modules. `with_extension_named()` changes a module's canonical name before prefixing.

Scopes affect naming only, not globals or userdata. `build()` rejects duplicate canonical or prefixed names with `BuildError`. Nested scopes and required prefixes are not supported.

## Globals only

Use `GlobalsOnly` instead of `ModuleImpl`, or the `globals_only!` macro for an unconfigured extension:

```rust
use rquickjs::{Object, Result};
use rquickjs_extension::{globals_only, Extension, GlobalsOnly};

struct HelloExtension;
globals_only!(HelloExtension, "hello", |globals| {
    globals.set("hello", "world")?;
    Ok(())
});
```
