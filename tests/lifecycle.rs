#[cfg(feature = "futures")]
use rquickjs_extension::AsyncExtensions;

use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    Arc, Mutex,
};

use rquickjs::{runtime::PromiseHook, Context, Ctx, Error, JsLifetime, Result, Runtime};
use rquickjs_extension::{Extension, Extensions, LifecycleError};

#[derive(Clone, Default, JsLifetime)]
struct Options {
    events: Arc<Mutex<Vec<String>>>,
    drops: Arc<AtomicUsize>,
    hook_calls: Arc<AtomicUsize>,
    cleanup_fails: Arc<AtomicBool>,
    setup_fails: bool,
    init_fails: bool,
    hook: bool,
}

struct Probe<const N: usize>;

#[derive(Default, JsLifetime)]
struct ContextState([Option<Options>; 3]);

impl<const N: usize> Probe<N> {
    fn record(options: &Options, operation: &str) {
        options
            .events
            .lock()
            .unwrap()
            .push(format!("{}:{operation}", <Self as Extension>::id()));
    }

    fn setup_resources(options: &Options) -> Result<()> {
        Self::record(options, "setup");
        if options.setup_fails {
            Err(Error::Unknown)
        } else {
            Ok(())
        }
    }

    fn shutdown_resources(options: &Options) -> Result<()> {
        Self::record(options, "shutdown");
        if options.cleanup_fails.load(SeqCst) {
            Err(Error::Unknown)
        } else {
            Ok(())
        }
    }
}

impl<const N: usize> Extension for Probe<N> {
    type Options = Options;

    fn id() -> &'static str {
        ["a", "b", "c"][N]
    }

    fn setup(runtime: &Runtime, options: &Options) -> Result<()> {
        if options.hook {
            runtime.set_promise_hook(Some(counting_hook(options.hook_calls.clone())));
        }
        Self::setup_resources(options)
    }

    fn setup_context(ctx: &Ctx<'_>, options: &Options) -> Result<()> {
        let name: String = ctx.globals().get("name")?;
        Self::record(options, &format!("init:{name}"));
        assert!(ctx.userdata::<Options>().is_none() || N > 0);
        // Keep cleanup state even when setup fails before options are published.
        let mut state = ctx
            .remove_userdata::<ContextState>()?
            .map(|state| *state)
            .unwrap_or_default();
        state.0[N] = Some(options.clone());
        ctx.store_userdata(state)?;
        if N == 0 {
            ctx.store_userdata(DropMarker(options.drops.clone()))?;
        }
        if options.init_fails {
            Err(Error::Unknown)
        } else {
            Ok(())
        }
    }

    fn shutdown_context(ctx: &Ctx<'_>) -> Result<()> {
        let state = ctx.userdata::<ContextState>().unwrap();
        let options = state.0[N].as_ref().unwrap();
        let name: String = ctx.globals().get("name")?;
        Self::record(options, &format!("context_shutdown:{name}"));
        assert!(ctx.userdata::<DropMarker>().is_some());
        if options.cleanup_fails.load(SeqCst) {
            Err(Error::Unknown)
        } else {
            Ok(())
        }
    }

    fn shutdown(runtime: &Runtime, options: &Options) -> Result<()> {
        Self::shutdown_resources(options)?;
        if options.hook {
            runtime.set_promise_hook(None);
        }
        Ok(())
    }
}

#[cfg(feature = "futures")]
impl<const N: usize> rquickjs_extension::AsyncExtension for Probe<N> {
    type Options = Options;

    fn id() -> &'static str {
        <Self as Extension>::id()
    }

    async fn setup(_: &rquickjs::AsyncRuntime, options: &Options) -> Result<()> {
        tokio::task::yield_now().await;
        Self::setup_resources(options)
    }

    async fn setup_context(ctx: &Ctx<'_>, options: &Options) -> Result<()> {
        tokio::task::yield_now().await;
        <Self as Extension>::setup_context(ctx, options)
    }

    async fn shutdown_context(ctx: &Ctx<'_>) -> Result<()> {
        tokio::task::yield_now().await;
        <Self as Extension>::shutdown_context(ctx)
    }

    async fn shutdown(_: &rquickjs::AsyncRuntime, options: &Options) -> Result<()> {
        tokio::task::yield_now().await;
        Self::shutdown_resources(options)
    }
}

#[derive(JsLifetime)]
struct DropMarker(Arc<AtomicUsize>);

impl Drop for DropMarker {
    fn drop(&mut self) {
        self.0.fetch_add(1, SeqCst);
    }
}

fn counting_hook(calls: Arc<AtomicUsize>) -> PromiseHook {
    Box::new(move |_, _, _, _| {
        calls.fetch_add(1, SeqCst);
    })
}

fn context(runtime: &Runtime, name: &str) -> Context {
    let context = Context::full(runtime).unwrap();
    context.with(|ctx| ctx.globals().set("name", name).unwrap());
    context
}

fn promise(context: &Context) {
    context.with(|ctx| ctx.eval::<(), _>("void Promise.resolve(1)").unwrap());
}

fn take_events(options: &Options) -> Vec<String> {
    std::mem::take(&mut *options.events.lock().unwrap())
}

#[test]
fn deferred_setup_multiple_contexts_and_reverse_teardown() {
    let options = Options::default();
    let definitions = Extensions::builder()
        .with_extension::<Probe<0>>(options.clone())
        .with_extension::<Probe<1>>(options.clone())
        .build()
        .unwrap();
    assert!(take_events(&options).is_empty());

    let runtime = Runtime::new().unwrap();
    let mut owner = definitions.setup(&runtime).unwrap();
    assert_eq!(take_events(&options), ["a:setup", "b:setup"]);
    for name in ["first", "second"] {
        let context = context(&runtime, name);
        owner.setup_context(&context).unwrap();
        context.with(|ctx| assert!(ctx.userdata::<Options>().is_some()));
        // Only the owner's clone survives this iteration.
    }
    assert_eq!(options.drops.load(SeqCst), 0);
    assert_eq!(
        take_events(&options),
        [
            "a:init:first",
            "b:init:first",
            "a:init:second",
            "b:init:second"
        ]
    );
    owner.shutdown().unwrap();
    assert_eq!(
        take_events(&options),
        [
            "b:context_shutdown:second",
            "a:context_shutdown:second",
            "b:context_shutdown:first",
            "a:context_shutdown:first",
            "b:shutdown",
            "a:shutdown",
        ]
    );
    assert_eq!(options.drops.load(SeqCst), 2);
    owner.shutdown().unwrap();
    assert!(take_events(&options).is_empty());
}

#[test]
fn targeted_shutdown_detaches_only_the_chosen_context_and_rejects_invalid_contexts() {
    let options = Options::default();
    let runtime = Runtime::new().unwrap();
    let other = Runtime::new().unwrap();
    let mut owner = Extensions::builder()
        .with_extension::<Probe<0>>(options.clone())
        .with_extension::<Probe<1>>(options.clone())
        .build()
        .unwrap()
        .setup(&runtime)
        .unwrap();
    let first = context(&runtime, "first");
    let second = context(&runtime, "second");
    owner.setup_context(&first).unwrap();
    owner.setup_context(&second).unwrap();
    drop(second);
    take_events(&options);

    let unknown = context(&runtime, "unknown");
    let foreign = context(&other, "foreign");
    assert!(matches!(
        owner.shutdown_context(&unknown),
        Err(LifecycleError::ContextNotInitialized)
    ));
    assert!(matches!(
        owner.shutdown_context(&foreign),
        Err(LifecycleError::WrongRuntime)
    ));
    assert!(take_events(&options).is_empty());

    owner.shutdown_context(&first.clone()).unwrap();
    assert_eq!(
        take_events(&options),
        ["b:context_shutdown:first", "a:context_shutdown:first"]
    );
    assert!(matches!(
        owner.shutdown_context(&first),
        Err(LifecycleError::ContextNotInitialized)
    ));
    assert_eq!(options.drops.load(SeqCst), 0);
    first.with(|ctx| assert_eq!(ctx.eval::<usize, _>("1 + 1").unwrap(), 2));
    drop(first);
    assert_eq!(options.drops.load(SeqCst), 1);

    owner.setup_context(&unknown).unwrap();
    drop(unknown);
    assert_eq!(take_events(&options), ["a:init:unknown", "b:init:unknown"]);
    assert_eq!(options.drops.load(SeqCst), 1);
    owner.shutdown().unwrap();
    assert_eq!(
        take_events(&options),
        [
            "b:context_shutdown:unknown",
            "a:context_shutdown:unknown",
            "b:context_shutdown:second",
            "a:context_shutdown:second",
            "b:shutdown",
            "a:shutdown",
        ]
    );
    assert_eq!(options.drops.load(SeqCst), 3);
    assert!(matches!(
        owner.shutdown_context(&foreign),
        Err(LifecycleError::Closed)
    ));
    assert!(take_events(&options).is_empty());
}

#[test]
fn rejects_wrong_runtime_repeated_context_and_closed_owner() {
    let options = Options::default();
    let runtime = Runtime::new().unwrap();
    let other = Runtime::new().unwrap();
    let mut owner = Extensions::builder()
        .with_extension::<Probe<0>>(options.clone())
        .build()
        .unwrap()
        .setup(&runtime)
        .unwrap();
    let foreign = context(&other, "foreign");
    assert!(matches!(
        owner.setup_context(&foreign),
        Err(LifecycleError::WrongRuntime)
    ));
    let local = context(&runtime, "local");
    owner.setup_context(&local).unwrap();
    assert!(matches!(
        owner.setup_context(&local.clone()),
        Err(LifecycleError::ContextAlreadyInitialized)
    ));
    assert_eq!(take_events(&options), ["a:setup", "a:init:local"]);
    owner.shutdown().unwrap();
    let fresh = context(&runtime, "fresh");
    assert!(matches!(
        owner.setup_context(&fresh),
        Err(LifecycleError::Closed)
    ));
    owner.shutdown().unwrap();
    assert_eq!(
        take_events(&options),
        ["a:context_shutdown:local", "a:shutdown"]
    );
}

#[test]
fn setup_failure_rolls_back_only_attempted_extensions_in_reverse() {
    let options = Options::default();
    let runtime = Runtime::new().unwrap();
    let result = Extensions::builder()
        .with_extension::<Probe<0>>(options.clone())
        .with_extension::<Probe<1>>(Options {
            setup_fails: true,
            ..options.clone()
        })
        .with_extension::<Probe<2>>(options.clone())
        .build()
        .unwrap()
        .setup(&runtime);
    assert!(matches!(
        result,
        Err(LifecycleError::Lifecycle {
            extension_id: "b",
            operation: "setup",
            ..
        })
    ));
    assert_eq!(
        take_events(&options),
        ["a:setup", "b:setup", "b:shutdown", "a:shutdown",]
    );
}

#[test]
fn failed_context_is_retained_and_cleanup_errors_are_aggregated_and_retryable() {
    let options = Options::default();
    let failing = Options {
        init_fails: true,
        cleanup_fails: Arc::new(AtomicBool::new(true)),
        ..options.clone()
    };
    let runtime = Runtime::new().unwrap();
    let mut owner = Extensions::builder()
        .with_extension::<Probe<0>>(options.clone())
        .with_extension::<Probe<1>>(failing.clone())
        .with_extension::<Probe<2>>(options.clone())
        .build()
        .unwrap()
        .setup(&runtime)
        .unwrap();
    let failed = context(&runtime, "failed");
    assert!(matches!(
        owner.setup_context(&failed),
        Err(LifecycleError::Lifecycle {
            extension_id: "b",
            operation: "setup_context",
            ..
        })
    ));
    assert!(matches!(
        owner.setup_context(&failed),
        Err(LifecycleError::ContextAlreadyInitialized)
    ));
    take_events(&options);

    let error = owner.shutdown().unwrap_err();
    let LifecycleError::Multiple(errors) = error else {
        panic!("expected aggregated cleanup errors: {error:?}")
    };
    assert_eq!(errors.len(), 2);
    for (error, expected) in errors.iter().zip(["shutdown_context", "shutdown"]) {
        assert!(
            matches!(error, LifecycleError::Lifecycle { extension_id: "b", operation, .. } if *operation == expected)
        );
    }
    let cleanup = [
        "b:context_shutdown:failed",
        "a:context_shutdown:failed",
        "c:shutdown",
        "b:shutdown",
        "a:shutdown",
    ];
    assert_eq!(take_events(&options), cleanup);
    assert_eq!(options.drops.load(SeqCst), 0);
    assert!(matches!(
        owner.shutdown_context(&failed),
        Err(LifecycleError::Lifecycle {
            extension_id: "b",
            operation: "shutdown_context",
            ..
        })
    ));
    assert_eq!(
        take_events(&options),
        ["b:context_shutdown:failed", "a:context_shutdown:failed"]
    );
    drop(failed);
    let fresh = context(&runtime, "fresh");
    assert!(matches!(
        owner.setup_context(&fresh),
        Err(LifecycleError::Closing)
    ));
    failing.cleanup_fails.store(false, SeqCst);
    owner.shutdown().unwrap();
    assert_eq!(take_events(&options), cleanup);
    assert_eq!(options.drops.load(SeqCst), 1);
    owner.shutdown().unwrap();
    assert!(take_events(&options).is_empty());
}

#[test]
fn hookless_owner_preserves_host_hook() {
    let runtime = Runtime::new().unwrap();
    let host_calls = Arc::new(AtomicUsize::new(0));
    runtime.set_promise_hook(Some(counting_hook(host_calls.clone())));
    let context = context(&runtime, "host");
    let mut owner = Extensions::builder()
        .with_extension::<Probe<0>>(Options::default())
        .build()
        .unwrap()
        .setup(&runtime)
        .unwrap();
    promise(&context);
    let before = host_calls.load(SeqCst);
    assert!(before > 0);
    owner.shutdown().unwrap();
    promise(&context);
    assert!(host_calls.load(SeqCst) > before);
}

#[test]
fn extension_manages_hook_until_its_successful_shutdown() {
    let options = Options {
        hook: true,
        ..Options::default()
    };
    let runtime = Runtime::new().unwrap();
    let mut owner = Extensions::builder()
        .with_extension::<Probe<0>>(options.clone())
        .build()
        .unwrap()
        .setup(&runtime)
        .unwrap();
    assert_eq!(take_events(&options), ["a:setup"]);
    let first = context(&runtime, "first");
    let second = context(&runtime, "second");
    // Hooks must tolerate contexts before setup_context has run.
    promise(&first);
    assert!(options.hook_calls.load(SeqCst) > 0);
    owner.setup_context(&first).unwrap();
    owner.setup_context(&second).unwrap();
    options.cleanup_fails.store(true, SeqCst);
    assert!(owner.shutdown().is_err());
    let before = options.hook_calls.load(SeqCst);
    promise(&second);
    assert!(options.hook_calls.load(SeqCst) > before);
    options.cleanup_fails.store(false, SeqCst);
    owner.shutdown().unwrap();
    let before = options.hook_calls.load(SeqCst);
    promise(&first);
    assert_eq!(options.hook_calls.load(SeqCst), before);
    // Idempotent shutdown must not remove a subsequently installed host hook.
    let host_calls = Arc::new(AtomicUsize::new(0));
    runtime.set_promise_hook(Some(counting_hook(host_calls.clone())));
    owner.shutdown().unwrap();
    promise(&first);
    assert!(host_calls.load(SeqCst) > 0);
}

#[cfg(feature = "futures")]
mod asynchronous {
    use super::*;
    use rquickjs::{AsyncContext, AsyncRuntime};
    use tokio::{
        sync::oneshot,
        time::{timeout, Duration},
    };

    #[derive(Clone, Default, JsLifetime)]
    struct WorkerOptions {
        events: Arc<Mutex<Vec<&'static str>>>,
        state: Arc<Mutex<Option<WorkerState>>>,
    }

    struct Worker;
    struct WorkerState {
        cancel: Option<oneshot::Sender<()>>,
        done: Option<oneshot::Receiver<()>>,
        started: Option<(oneshot::Receiver<()>, oneshot::Sender<()>)>,
    }

    impl rquickjs_extension::AsyncExtension for Worker {
        type Options = WorkerOptions;

        fn id() -> &'static str {
            "worker"
        }

        async fn setup(_: &AsyncRuntime, options: &WorkerOptions) -> Result<()> {
            // Keeping Rc across an await verifies lifecycle futures need not be Send.
            let marker = std::rc::Rc::new(());
            tokio::task::yield_now().await;
            assert_eq!(std::rc::Rc::strong_count(&marker), 1);
            let (cancel, cancelled) = oneshot::channel();
            let (complete, done) = oneshot::channel();
            *options.state.lock().unwrap() = Some(WorkerState {
                cancel: Some(cancel),
                done: Some(done),
                started: Some((cancelled, complete)),
            });
            options.events.lock().unwrap().push("async_setup");
            Ok(())
        }

        async fn setup_context(ctx: &Ctx<'_>, options: &WorkerOptions) -> Result<()> {
            tokio::task::yield_now().await;
            let (cancelled, complete) = options
                .state
                .lock()
                .unwrap()
                .as_mut()
                .unwrap()
                .started
                .take()
                .unwrap();
            let events = options.events.clone();
            ctx.spawn(async move {
                cancelled.await.unwrap();
                events.lock().unwrap().push("worker_done");
                complete.send(()).unwrap();
            });
            options.events.lock().unwrap().push("async_setup_context");
            ctx.globals().set("worker_ready", true)?;
            Ok(())
        }

        async fn shutdown_context(ctx: &Ctx<'_>) -> Result<()> {
            let options = ctx.userdata::<WorkerOptions>().unwrap().clone();
            tokio::task::yield_now().await;
            options
                .events
                .lock()
                .unwrap()
                .push("async_shutdown_context");
            options
                .state
                .lock()
                .unwrap()
                .as_mut()
                .unwrap()
                .cancel
                .take()
                .unwrap()
                .send(())
                .unwrap();
            Ok(())
        }

        async fn shutdown(_: &AsyncRuntime, options: &WorkerOptions) -> Result<()> {
            let done = options
                .state
                .lock()
                .unwrap()
                .as_mut()
                .unwrap()
                .done
                .take()
                .unwrap();
            done.await.unwrap();
            options.events.lock().unwrap().push("async_shutdown");
            Ok(())
        }
    }

    #[tokio::test]
    async fn async_setup_failure_preserves_primary_error_and_reverse_rollback_errors() {
        let options = Options::default();
        let runtime = AsyncRuntime::new().unwrap();
        let result = AsyncExtensions::builder()
            .with_extension::<Probe<0>>(options.clone())
            .with_extension::<Probe<1>>(Options {
                setup_fails: true,
                cleanup_fails: Arc::new(AtomicBool::new(true)),
                ..options.clone()
            })
            .with_extension::<Probe<2>>(options.clone())
            .build()
            .unwrap()
            .setup(&runtime)
            .await;
        let Err(LifecycleError::Multiple(errors)) = result else {
            panic!("expected primary setup and rollback errors");
        };
        assert_eq!(errors.len(), 2);
        for (error, expected) in errors.iter().zip(["setup", "shutdown"]) {
            assert!(matches!(
                error,
                LifecycleError::Lifecycle {
                    extension_id: "b",
                    operation,
                    source: Error::Unknown,
                } if *operation == expected
            ));
        }
        assert_eq!(
            take_events(&options),
            ["a:setup", "b:setup", "b:shutdown", "a:shutdown",]
        );
    }

    #[tokio::test]
    async fn async_targeted_shutdown_retries_partial_contexts_without_closing_owner() {
        let options = Options {
            cleanup_fails: Arc::new(AtomicBool::new(true)),
            ..Options::default()
        };
        let runtime = AsyncRuntime::new().unwrap();
        let mut owner = AsyncExtensions::builder()
            .with_extension::<Probe<0>>(options.clone())
            .with_extension::<Probe<1>>(Options {
                init_fails: true,
                ..options.clone()
            })
            .with_extension::<Probe<2>>(options.clone())
            .build()
            .unwrap()
            .setup(&runtime)
            .await
            .unwrap();
        let first = AsyncContext::full(&runtime).await.unwrap();
        first
            .with(|ctx| ctx.globals().set("name", "first").unwrap())
            .await;
        assert!(matches!(
            owner.setup_context(&first).await,
            Err(LifecycleError::Lifecycle {
                extension_id: "b",
                operation: "setup_context",
                ..
            })
        ));
        take_events(&options);

        let error = owner.shutdown_context(&first).await.unwrap_err();
        let LifecycleError::Multiple(errors) = error else {
            panic!("expected aggregated context cleanup errors: {error:?}")
        };
        assert_eq!(errors.len(), 2);
        for (error, expected) in errors.iter().zip(["b", "a"]) {
            assert!(matches!(
                error,
                LifecycleError::Lifecycle {
                    extension_id,
                    operation: "shutdown_context",
                    source: Error::Unknown,
                } if *extension_id == expected
            ));
        }
        assert_eq!(
            take_events(&options),
            ["b:context_shutdown:first", "a:context_shutdown:first"]
        );
        assert!(matches!(
            owner.setup_context(&first).await,
            Err(LifecycleError::ContextAlreadyInitialized)
        ));

        let second = AsyncContext::full(&runtime).await.unwrap();
        second
            .with(|ctx| ctx.globals().set("name", "second").unwrap())
            .await;
        assert!(matches!(
            owner.setup_context(&second).await,
            Err(LifecycleError::Lifecycle {
                extension_id: "b",
                operation: "setup_context",
                ..
            })
        ));
        drop(second);
        assert_eq!(take_events(&options), ["a:init:second", "b:init:second"]);
        assert_eq!(options.drops.load(SeqCst), 0);

        options.cleanup_fails.store(false, SeqCst);
        owner.shutdown_context(&first.clone()).await.unwrap();
        assert_eq!(
            take_events(&options),
            ["b:context_shutdown:first", "a:context_shutdown:first"]
        );
        assert!(matches!(
            owner.shutdown_context(&first).await,
            Err(LifecycleError::ContextNotInitialized)
        ));
        drop(first);
        assert_eq!(options.drops.load(SeqCst), 1);
        owner.shutdown().await.unwrap();
        assert_eq!(
            take_events(&options),
            [
                "b:context_shutdown:second",
                "a:context_shutdown:second",
                "c:shutdown",
                "b:shutdown",
                "a:shutdown",
            ]
        );
        assert_eq!(options.drops.load(SeqCst), 2);
    }

    #[tokio::test]
    async fn async_lifecycle_awaits_context_callbacks_and_drives_spawned_work() {
        timeout(Duration::from_secs(5), async {
            let runtime = AsyncRuntime::new().unwrap();
            let events = WorkerOptions::default();
            let sync = Options::default();
            let mut owner = AsyncExtensions::builder()
                .with_extension::<Probe<0>>(sync.clone())
                .with_scope(
                    rquickjs_extension::AsyncExtensionScope::new()
                        .with_extension::<Worker>(events.clone()),
                )
                .build()
                .unwrap()
                .setup(&runtime)
                .await
                .unwrap();
            assert_eq!(*events.events.lock().unwrap(), ["async_setup"]);
            assert_eq!(take_events(&sync), ["a:setup"]);
            let context = AsyncContext::full(&runtime).await.unwrap();
            context
                .with(|ctx| {
                    ctx.globals().set("name", "async").unwrap();
                    ctx.spawn(std::future::pending::<()>());
                })
                .await;
            owner.setup_context(&context).await.unwrap();
            context
                .with(|ctx| assert!(ctx.globals().get::<_, bool>("worker_ready").unwrap()))
                .await;
            assert_eq!(
                *events.events.lock().unwrap(),
                ["async_setup", "async_setup_context"]
            );
            assert!(matches!(
                owner.setup_context(&context).await,
                Err(LifecycleError::ContextAlreadyInitialized)
            ));
            drop(context);
            assert_eq!(sync.drops.load(SeqCst), 0);
            owner.shutdown().await.unwrap();
            assert!(
                runtime.is_job_pending().await,
                "unrelated work must remain pending"
            );
            assert_eq!(
                *events.events.lock().unwrap(),
                [
                    "async_setup",
                    "async_setup_context",
                    "async_shutdown_context",
                    "worker_done",
                    "async_shutdown"
                ]
            );
            assert_eq!(
                take_events(&sync),
                ["a:init:async", "a:context_shutdown:async", "a:shutdown"]
            );
            assert_eq!(sync.drops.load(SeqCst), 1);
            owner.shutdown().await.unwrap();
            assert!(take_events(&sync).is_empty());
        })
        .await
        .expect("shutdown must drive the context's cancellation future");
    }
}
