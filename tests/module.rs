use rquickjs::{AsyncContext, AsyncRuntime, CatchResultExt, Function, Module, Object, Result};
use rquickjs_extension::{Extension, ExtensionBuilder, ModuleImpl};

use self::common::{Printer, PrinterOptions};

mod common;

struct PrinterExtension {
    options: PrinterOptions,
}

impl PrinterExtension {
    pub fn new<T: Into<String>>(target: T) -> Self {
        Self {
            options: PrinterOptions {
                target: target.into(),
            },
        }
    }
}

impl Extension<PrinterOptions> for PrinterExtension {
    type Implementation = ModuleImpl<PrinterOptions>;

    fn implementation() -> &'static Self::Implementation {
        &ModuleImpl {
            declare: |decl| {
                decl.declare("default")?;
                Ok(())
            },
            evaluate: |_ctx, exports, options| {
                exports.export("default", Printer::new(options.target.clone()))?;
                Ok(())
            },
            name: "printer",
        }
    }

    fn options(self) -> PrinterOptions {
        self.options
    }

    fn globals(globals: &Object<'_>, options: &PrinterOptions) -> Result<()> {
        globals.set("global_printer", Printer::new(options.target.clone()))?;
        Ok(())
    }
}

#[tokio::test]
async fn test_extension() {
    let rt = AsyncRuntime::new().unwrap();

    let (loader, resolver, initalizer) = ExtensionBuilder::new()
        .with_extension(PrinterExtension::new("john"))
        .build();

    rt.set_loader(resolver, loader).await;

    let ctx = AsyncContext::full(&rt).await.unwrap();

    ctx.async_with(async move |ctx| {
        initalizer.init(&ctx).unwrap();

        let (module, module_eval) = Module::declare(
            ctx.clone(),
            "test",
            r#"
            import printer from "printer";
            export function testFunc() {
                return printer.print();
            }
        "#,
        )
        .unwrap()
        .eval()
        .unwrap();
        module_eval.into_future::<()>().await.unwrap();
        let result = module
            .get::<_, Function>("testFunc")
            .unwrap()
            .call::<_, String>(())
            .unwrap();
        assert_eq!(result, "hello john");
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn test_extension_named() {
    let rt = AsyncRuntime::new().unwrap();

    let (loader, resolver, initalizer) = ExtensionBuilder::new()
        .with_extension_named(PrinterExtension::new("arnold"), "custom_printer")
        .build();

    rt.set_loader(resolver, loader).await;

    let ctx = AsyncContext::full(&rt).await.unwrap();

    ctx.async_with(async move |ctx| {
        initalizer.init(&ctx).unwrap();

        let (module, module_eval) = Module::declare(
            ctx.clone(),
            "test",
            r#"
            import printer from "custom_printer";
            export function testFunc() {
                return printer.print();
            }
        "#,
        )
        .unwrap()
        .eval()
        .unwrap();
        module_eval.into_future::<()>().await.unwrap();
        let result = module
            .get::<_, Function>("testFunc")
            .unwrap()
            .call::<_, String>(())
            .unwrap();
        assert_eq!(result, "hello arnold");
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn test_extension_global() {
    let rt = AsyncRuntime::new().unwrap();

    let (loader, resolver, initalizer) = ExtensionBuilder::new()
        .with_extension(PrinterExtension::new("david"))
        .build();

    rt.set_loader(resolver, loader).await;

    let ctx = AsyncContext::full(&rt).await.unwrap();

    ctx.async_with(async move |ctx| {
        initalizer.init(&ctx).unwrap();

        let result = ctx
            .eval::<String, _>(
                r#"
            global_printer.print()
        "#,
            )
            .catch(&ctx)
            .unwrap();
        assert_eq!(result, "hello david");
    })
    .await
    .unwrap();
}

#[test]
fn test_extension_options_are_context_local() {
    use rquickjs::{Context, Runtime};

    let rt = Runtime::new().unwrap();
    let (loader, resolver, first_initializer) = ExtensionBuilder::new()
        .with_extension(PrinterExtension::new("john"))
        .build();
    let (_, _, second_initializer) = ExtensionBuilder::new()
        .with_extension(PrinterExtension::new("arnold"))
        .build();
    rt.set_loader(resolver, loader);

    let first = Context::full(&rt).unwrap();
    let second = Context::full(&rt).unwrap();
    first.with(|ctx| first_initializer.init(&ctx).unwrap());
    second.with(|ctx| second_initializer.init(&ctx).unwrap());

    for (context, expected) in [(&first, "john"), (&second, "arnold")] {
        context.with(|ctx| {
            assert_eq!(ctx.userdata::<PrinterOptions>().unwrap().target, expected);
            assert!(ctx.runtime_userdata::<PrinterOptions>().is_none());
            let global: String = ctx.eval("global_printer.print()").unwrap();
            assert_eq!(global, format!("hello {expected}"));

            let (module, evaluation) = Module::declare(
                ctx.clone(),
                "test",
                r#"
                    import printer from "printer";
                    export const result = printer.print();
                "#,
            )
            .unwrap()
            .eval()
            .unwrap();
            evaluation.finish::<()>().unwrap();
            let result: String = module.get("result").unwrap();
            assert_eq!(result, format!("hello {expected}"));
        });
    }
}

#[test]
fn test_initializer_is_reusable_across_contexts() {
    use rquickjs::{Context, Runtime};

    let rt = Runtime::new().unwrap();
    let (loader, resolver, initializer) = ExtensionBuilder::new()
        .with_extension(PrinterExtension::new("john"))
        .build();
    rt.set_loader(resolver, loader);

    let first = Context::full(&rt).unwrap();
    first.with(|ctx| {
        initializer.init(&ctx).unwrap();
        let mut options = ctx.remove_userdata::<PrinterOptions>().unwrap().unwrap();
        options.target = "jane".to_string();
        ctx.store_userdata(*options).unwrap();
    });

    let second = Context::full(&rt).unwrap();
    second.with(|ctx| initializer.init(&ctx).unwrap());

    for (context, expected) in [(&first, "jane"), (&second, "john")] {
        context.with(|ctx| {
            assert_eq!(ctx.userdata::<PrinterOptions>().unwrap().target, expected);
            assert!(ctx.runtime_userdata::<PrinterOptions>().is_none());
            assert_eq!(
                ctx.eval::<String, _>("global_printer.print()").unwrap(),
                "hello john"
            );

            let (module, evaluation) = Module::declare(
                ctx.clone(),
                "test",
                r#"
                    import printer from "printer";
                    export const result = printer.print();
                "#,
            )
            .unwrap()
            .eval()
            .unwrap();
            evaluation.finish::<()>().unwrap();
            let result: String = module.get("result").unwrap();
            assert_eq!(result, format!("hello {expected}"));
        });
    }
}

#[test]
fn test_initializer_is_reusable_after_failure() {
    use rquickjs::{Context, Error, Runtime};

    let rt = Runtime::new().unwrap();
    let (_, _, initializer) = ExtensionBuilder::new()
        .with_extension(PrinterExtension::new("john"))
        .build();
    let first = Context::full(&rt).unwrap();
    first.with(|ctx| {
        ctx.store_userdata(1_i32).unwrap();
        let guard = ctx.userdata::<i32>().unwrap();
        assert!(matches!(initializer.init(&ctx), Err(Error::UserData(_))));
        assert!(ctx.userdata::<PrinterOptions>().is_none());
        drop(guard);
    });

    let second = Context::full(&rt).unwrap();
    second.with(|ctx| {
        initializer.init(&ctx).unwrap();
        assert_eq!(ctx.userdata::<PrinterOptions>().unwrap().target, "john");
        assert_eq!(
            ctx.eval::<String, _>("global_printer.print()").unwrap(),
            "hello john"
        );
    });
}
