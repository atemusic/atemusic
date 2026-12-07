//! Tests de los helpers de `bridge`: trabajo bloqueante/async fuera del hilo de GTK con
//! entrega del resultado en el hilo que corre el bucle de glib.
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use app::bridge;
use relm4::gtk::glib;

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap()
}

/// Ejecuta `body` con un contexto glib propio como hilo por defecto y corre el bucle hasta que
/// `body` (o sus `done`) llamen a `quit`; falla si pasan 5 s.
///
/// El timeout se adjunta explícitamente a `ctx` (no al contexto por defecto de glib, que los
/// tests en paralelo se disputarían y que nunca se itera en este bucle).
fn with_loop(body: impl FnOnce(glib::MainLoop)) {
    let ctx = glib::MainContext::new();
    ctx.with_thread_default(|| {
        let lp = glib::MainLoop::new(Some(&ctx), false);
        // `Arc` + atómico porque el cierre del timeout debe ser `Send`.
        let timed_out = Arc::new(AtomicBool::new(false));
        let (l2, t2) = (lp.clone(), timed_out.clone());
        glib::timeout_source_new(Duration::from_secs(5), None, glib::Priority::DEFAULT, move || {
            t2.store(true, Ordering::SeqCst);
            l2.quit();
            glib::ControlFlow::Break
        })
        .attach(Some(&ctx));
        body(lp.clone());
        lp.run();
        assert!(!timed_out.load(Ordering::SeqCst), "timeout: done no se llamó");
    })
    .unwrap();
}

#[test]
fn run_blocking_delivers_result_on_main_thread() {
    let rt = runtime();
    let out = Rc::new(RefCell::new(None));
    let me = std::thread::current().id();
    let o = out.clone();
    with_loop(|lp| {
        bridge::run_blocking(rt.handle(), || 21 * 2, move |r| {
            *o.borrow_mut() = Some((r, std::thread::current().id()));
            lp.quit();
        });
    });
    assert_eq!(out.take(), Some((Some(42), me)));
}

#[test]
fn run_blocking_panic_gives_none() {
    let rt = runtime();
    let out = Rc::new(RefCell::new(None));
    let o = out.clone();
    with_loop(|lp| {
        bridge::run_blocking(rt.handle(), || -> i32 { panic!("boom") }, move |r| {
            *o.borrow_mut() = Some(r);
            lp.quit();
        });
    });
    assert_eq!(out.take(), Some(None));
}

#[test]
fn run_async_delivers_result() {
    let rt = runtime();
    let out = Rc::new(RefCell::new(None));
    let o = out.clone();
    with_loop(|lp| {
        bridge::run_async(
            rt.handle(),
            async {
                tokio::time::sleep(Duration::from_millis(10)).await;
                "ok"
            },
            move |r| {
                *o.borrow_mut() = Some(r);
                lp.quit();
            },
        );
    });
    assert_eq!(out.take(), Some(Some("ok")));
}

#[test]
fn two_calls_each_done_once() {
    let rt = runtime();
    let count = Rc::new(Cell::new(0u32));
    let c = count.clone();
    with_loop(|lp| {
        for i in 0..2 {
            let (c, lp) = (c.clone(), lp.clone());
            bridge::run_blocking(rt.handle(), move || i, move |_| {
                c.set(c.get() + 1);
                if c.get() == 2 {
                    lp.quit();
                }
            });
        }
    });
    assert_eq!(count.get(), 2);
}

#[test]
fn unblock_returns_value_and_none_on_panic() {
    let rt = runtime();
    rt.block_on(async {
        assert_eq!(bridge::unblock(|| 7).await, Some(7));
        assert_eq!(bridge::unblock(|| -> i32 { panic!() }).await, None);
    });
}
