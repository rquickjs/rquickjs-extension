#[cfg(feature = "futures")]
use rquickjs_extension::AsyncExtensions;

use rquickjs::{CatchResultExt, Context, Runtime};
use rquickjs_extension::{globals_only, Extension, Extensions};

use self::common::{Printer, PrinterOptions};

mod common;

struct PrinterExtension;

impl Extension for PrinterExtension {
    type Options = PrinterOptions;

    fn id() -> &'static str {
        "printer-extension"
    }

    fn setup_context(ctx: &rquickjs::Ctx<'_>, options: &PrinterOptions) -> rquickjs::Result<()> {
        let globals = ctx.globals();
        assert!(ctx.userdata::<PrinterOptions>().is_none());
        globals.set("global_printer", Printer::new(options.target.clone()))?;
        Ok(())
    }
}

struct PrinterExtension2;
globals_only!(PrinterExtension2, "printer-global", |globals| {
    globals.set("global_printer", Printer::new("emile".to_string()))?;
    Ok(())
});

#[test]
fn test_global() {
    let rt = Runtime::new().unwrap();
    let extensions = Extensions::builder()
        .with_extension::<PrinterExtension>(PrinterOptions {
            target: "world".into(),
        })
        .build()
        .unwrap();
    let mut owner = extensions.setup(&rt).unwrap();
    let context = Context::full(&rt).unwrap();
    owner.setup_context(&context).unwrap();

    context.with(|ctx| {
        let result = ctx
            .eval::<String, _>("global_printer.print()")
            .catch(&ctx)
            .unwrap();
        assert_eq!(result, "hello world");
    });
    owner.shutdown().unwrap();
}

#[cfg(feature = "futures")]
#[tokio::test]
async fn test_global_macro_async() {
    let runtime = rquickjs::AsyncRuntime::new().unwrap();
    let mut owner = AsyncExtensions::builder()
        .with_extension::<PrinterExtension2>(())
        .build()
        .unwrap()
        .setup(&runtime)
        .await
        .unwrap();
    let context = rquickjs::AsyncContext::full(&runtime).await.unwrap();
    owner.setup_context(&context).await.unwrap();
    context
        .with(|ctx| {
            let result: String = ctx.eval("global_printer.print()").catch(&ctx).unwrap();
            assert_eq!(result, "hello emile");
        })
        .await;
    owner.shutdown().await.unwrap();
}

#[test]
fn test_global_macro() {
    let rt = Runtime::new().unwrap();
    let extensions = Extensions::builder()
        .with_extension::<PrinterExtension2>(())
        .build()
        .unwrap();
    let mut owner = extensions.setup(&rt).unwrap();
    let first = Context::full(&rt).unwrap();
    let second = Context::full(&rt).unwrap();

    for context in [&first, &second] {
        owner.setup_context(context).unwrap();
        context.with(|ctx| {
            let result: String = ctx.eval("global_printer.print()").catch(&ctx).unwrap();
            assert_eq!(result, "hello emile");
        });
    }
    owner.shutdown().unwrap();
}
