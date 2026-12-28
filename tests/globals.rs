use rquickjs::{AsyncContext, AsyncRuntime, CatchResultExt, Object, Result};
use rquickjs_extension::{globals_only, Extension, ExtensionBuilder, GlobalsOnly};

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
    type Implementation = GlobalsOnly;

    fn id() -> &'static str {
        "printer-extension"
    }

    fn implementation() -> &'static Self::Implementation {
        &GlobalsOnly
    }

    fn options(self) -> PrinterOptions {
        self.options
    }

    fn globals(globals: &Object<'_>, options: &PrinterOptions) -> Result<()> {
        assert!(globals.ctx().userdata::<PrinterOptions>().is_none());
        globals.set("global_printer", Printer::new(options.target.clone()))?;
        Ok(())
    }
}

struct PrinterExtension2;
globals_only!(PrinterExtension2, "printer-global", |globals| {
    globals.set("global_printer", Printer::new("emile".to_string()))?;
    Ok(())
});

#[tokio::test]
async fn test_global() {
    let rt = AsyncRuntime::new().unwrap();

    let (loader, resolver, initalizer) = ExtensionBuilder::new()
        .with_extension(PrinterExtension::new("world"))
        .build()
        .unwrap();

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
        assert_eq!(result, "hello world");
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn test_global_macro() {
    let rt = AsyncRuntime::new().unwrap();
    let (loader, resolver, initializer) = ExtensionBuilder::new()
        .with_extension(PrinterExtension2)
        .build()
        .unwrap();
    rt.set_loader(resolver, loader).await;
    let first = AsyncContext::full(&rt).await.unwrap();
    let second = AsyncContext::full(&rt).await.unwrap();

    for context in [&first, &second] {
        context
            .with(|ctx| {
                initializer.init(&ctx).unwrap();
                let result: String = ctx.eval("global_printer.print()").catch(&ctx).unwrap();
                assert_eq!(result, "hello emile");
            })
            .await;
    }
}
