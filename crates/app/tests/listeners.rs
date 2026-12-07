//! Tests de `Listeners`: orden, poda de los oyentes muertos y altas durante un aviso.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use app::listeners::Listeners;

#[test]
fn notifies_in_registration_order() {
    let ls: Listeners<()> = Listeners::default();
    let out = Rc::new(RefCell::new(Vec::new()));
    for n in 1..=3 {
        let out = out.clone();
        ls.add(move |_| out.borrow_mut().push(n));
    }
    ls.notify(&());
    assert_eq!(*out.borrow(), vec![1, 2, 3]);
}

#[test]
fn weak_listener_is_pruned_when_owner_dropped() {
    struct Owner {
        count: Cell<u32>,
    }
    let ls: Listeners<()> = Listeners::default();
    let owner = Rc::new(Owner { count: Cell::new(0) });
    let seen = Rc::new(Cell::new(0));
    {
        let seen = seen.clone();
        ls.add_weak(&owner, move |o, _| {
            o.count.set(o.count.get() + 1);
            seen.set(o.count.get());
        });
    }
    ls.notify(&());
    assert_eq!(seen.get(), 1);
    assert_eq!(ls.len(), 1);
    drop(owner);
    ls.notify(&());
    assert_eq!(seen.get(), 1);
    assert_eq!(ls.len(), 0);
    assert!(ls.is_empty());
}

#[test]
fn add_during_notify_does_not_panic_and_skips_current() {
    let ls: Rc<Listeners<()>> = Rc::new(Listeners::default());
    let counter = Rc::new(Cell::new(0));
    {
        let inner = ls.clone();
        let counter = counter.clone();
        ls.add(move |_| {
            let counter = counter.clone();
            inner.add(move |_| counter.set(counter.get() + 1));
        });
    }
    ls.notify(&());
    assert_eq!(counter.get(), 0);
    assert_eq!(ls.len(), 2);
    ls.notify(&());
    assert_eq!(counter.get(), 1);
    assert_eq!(ls.len(), 3);
}

#[test]
fn added_listener_survives_pruning_in_same_notify() {
    let ls: Rc<Listeners<()>> = Rc::new(Listeners::default());
    let counter = Rc::new(Cell::new(0));
    // (a) Oyente ligado a un dueño que ya no existe: se poda en el primer aviso.
    let owner = Rc::new(());
    ls.add_weak(&owner, |_, _| {});
    drop(owner);
    // (b) Oyente que, la primera vez, apunta C mientras se avisa (poda y alta a la vez).
    {
        let inner = ls.clone();
        let counter = counter.clone();
        let added = Cell::new(false);
        ls.add(move |_| {
            if !added.replace(true) {
                let counter = counter.clone();
                inner.add(move |_| counter.set(counter.get() + 1));
            }
        });
    }
    ls.notify(&());
    // C no recibe el aviso en el que se apuntó, pero sobrevive a la poda de (a).
    assert_eq!(ls.len(), 2);
    assert_eq!(counter.get(), 0);
    ls.notify(&());
    assert_eq!(counter.get(), 1);
}

#[test]
fn reentrant_notify_does_not_panic() {
    let ls: Rc<Listeners<()>> = Rc::new(Listeners::default());
    let calls = Rc::new(Cell::new(0));
    let fired = Cell::new(false);
    {
        let inner = ls.clone();
        let calls = calls.clone();
        ls.add(move |_| {
            calls.set(calls.get() + 1);
            // Solo la primera vez vuelve a avisar sobre la misma lista.
            if !fired.replace(true) {
                inner.notify(&());
            }
        });
    }
    ls.notify(&());
    assert_eq!(calls.get(), 2);
}

#[test]
fn unsized_payload_works() {
    let ids: Listeners<[String]> = Listeners::default();
    let n = Rc::new(Cell::new(0));
    {
        let n = n.clone();
        ids.add(move |v| n.set(v.len()));
    }
    let v = ["a".to_string(), "b".to_string()];
    ids.notify(&v[..]);
    assert_eq!(n.get(), 2);

    let s: Listeners<str> = Listeners::default();
    let got = Rc::new(RefCell::new(String::new()));
    {
        let got = got.clone();
        s.add(move |t| *got.borrow_mut() = t.to_string());
    }
    s.notify("x");
    assert_eq!(*got.borrow(), "x");
}
