# rquickjs extension

[![github](https://img.shields.io/badge/github-rquickjs/rquickjs-extension.svg?style=for-the-badge&logo=github)](https://github.com/rquickjs/rquickjs-extension)
[![crates](https://img.shields.io/crates/v/rquickjs-extension.svg?style=for-the-badge&color=fc8d62&logo=rust)](https://crates.io/crates/rquickjs-extension)

Configurable JavaScript modules, globals, and runtime resources for [rquickjs](https://github.com/DelSkayn/rquickjs).

## Create and use an extension

Implement `Extension`, then register its type and options with `Extensions::builder()`.

```rust
use rquickjs::{Context, Ctx, JsLifetime, Result, Runtime};
use rquickjs_extension::{Extension, Extensions, Module};

#[derive(Clone, JsLifetime)]
struct UserOptions {
    user: String,
}

struct UserExtension;

impl Extension for UserExtension {
    type Options = UserOptions;

    fn id() -> &'static str {
        "user"
    }

    fn module() -> Option<&'static Module<Self::Options>> {
        Some(&Module {
            name: "user",
            declare: |decl| {
                decl.declare("user")?;
                Ok(())
            },
            evaluate: |_, exports, options| {
                exports.export("user", options.user.clone())?;
                Ok(())
            },
        })
    }

    fn setup_context(ctx: &Ctx<'_>, options: &Self::Options) -> Result<()> {
        ctx.globals().set("global_user", options.user.clone())
    }
}

fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let runtime = Runtime::new()?;
    let mut lifecycle = Extensions::builder()
        .with_extension::<UserExtension>(UserOptions { user: "alice".into() })
        .build()?
        .setup(&runtime)?;
    let context = Context::full(&runtime)?;
    lifecycle.setup_context(&context)?;
    context.with(|ctx| {
        assert_eq!(ctx.eval::<String, _>("global_user")?, "alice");
        Ok::<_, rquickjs::Error>(())
    })?;
    lifecycle.shutdown()?;
    Ok(())
}
```

The extension also exposes `import { user } from "user"`. Omit `module()` for a globals-only extension. The `JsLifetime` derive requires rquickjs's `macro` feature.

## Async extensions

For `AsyncRuntime`, implement `AsyncExtension` and use `AsyncExtensions::builder()`. Its setup and shutdown methods support `async fn`; their futures need not be `Send`. The example below uses Tokio to run `main`.

```rust
use rquickjs::{AsyncContext, AsyncRuntime, Ctx, Result};
use rquickjs_extension::{AsyncExtension, AsyncExtensions};

struct ReadyExtension;

impl AsyncExtension for ReadyExtension {
    type Options = ();

    fn id() -> &'static str {
        "ready"
    }

    async fn setup_context(ctx: &Ctx<'_>, _: &Self::Options) -> Result<()> {
        ctx.globals().set("ready", true)
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let runtime = AsyncRuntime::new()?;
    let mut lifecycle = AsyncExtensions::builder()
        .with_extension::<ReadyExtension>(())
        .build()?
        .setup(&runtime).await?;
    let context = AsyncContext::full(&runtime).await?;
    lifecycle.setup_context(&context).await?;
    context.with(|ctx| {
        assert!(ctx.eval::<bool, _>("ready")?);
        Ok::<_, rquickjs::Error>(())
    }).await?;
    lifecycle.shutdown().await?;
    Ok(())
}
```

Async support is enabled with the `futures` feature. Sync and async builders accept their respective extension traits; a type can implement both.

For a simple globals callback, `globals_only!` implements both traits when async support is enabled:

```rust
struct HelloExtension;
rquickjs_extension::globals_only!(HelloExtension, "hello", |globals| {
    globals.set("hello", "world")
});
```

## Import names and requirements

Group modules under an optional prefix with `ExtensionScope` or `AsyncExtensionScope`:

```rust
use rquickjs_extension::ExtensionScope;

let extensions = Extensions::builder()
    .with_scope(ExtensionScope::new()
        .with_optional_prefix("app:")
        .with_extension::<UserExtension>(UserOptions { user: "alice".into() }))
    .build()?;
```

Both `user` and `app:user` resolve to the same module instance within a context. Use `with_extension_named::<T>(options, name)` to override an import name. Scopes affect names, not globals or options.

`required_extensions()` lists extension IDs that must appear earlier in registration order. Requirements use `id()`, not import names. `build()` rejects missing earlier requirements and duplicate import names.

If the host has other module loaders, compose them with `extensions.with_loader(resolver, loader)` before `setup()`, which replaces the runtime's loader.
