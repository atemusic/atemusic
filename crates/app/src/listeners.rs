//! Listas de oyentes de un solo hilo (no `Send`), pensadas para el hilo de GTK pero sin
//! depender de GTK.
//!
//! Un aviso puede provocar que un oyente se apunte a la misma lista; por eso `notify` no
//! mantiene el `borrow` mientras llama. Los oyentes ligados a un dueño (`add_weak`) se
//! podan solos cuando el dueño muere.

use std::cell::RefCell;
use std::rc::Rc;

/// Oyente: devuelve `false` cuando ya no está vivo y hay que podarlo.
type Listener<T> = Rc<dyn Fn(&T) -> bool>;

/// Lista de oyentes de avisos de tipo `T` (puede ser no dimensionado: `str`, `[X]`).
pub struct Listeners<T: ?Sized + 'static> {
    list: RefCell<Vec<Listener<T>>>,
}

impl<T: ?Sized + 'static> Default for Listeners<T> {
    fn default() -> Self {
        Self {
            list: RefCell::new(Vec::new()),
        }
    }
}

impl<T: ?Sized + 'static> Listeners<T> {
    /// Apunta un oyente que vive para siempre.
    pub fn add(&self, f: impl Fn(&T) + 'static) {
        self.list.borrow_mut().push(Rc::new(move |v| {
            f(v);
            true
        }));
    }

    /// Apunta un oyente ligado a `owner`: si el dueño ya no existe no se llama y se poda.
    pub fn add_weak<P: 'static>(&self, owner: &Rc<P>, f: impl Fn(&Rc<P>, &T) + 'static) {
        let weak = Rc::downgrade(owner);
        self.list.borrow_mut().push(Rc::new(move |v| match weak.upgrade() {
            Some(p) => {
                f(&p, v);
                true
            }
            None => false,
        }));
    }

    /// Avisa a los oyentes en orden de alta. Los apuntados durante el aviso no lo reciben.
    pub fn notify(&self, v: &T) {
        // Copia de los `Rc` y se suelta el `borrow` antes de llamar: un oyente puede
        // apuntar otro a esta misma lista.
        let snapshot: Vec<Listener<T>> = self.list.borrow().clone();
        let dead: Vec<Listener<T>> = snapshot.iter().filter(|l| !l(v)).cloned().collect();
        if !dead.is_empty() {
            // Por puntero: no se pierden los oyentes añadidos durante el aviso.
            self.list
                .borrow_mut()
                .retain(|l| !dead.iter().any(|d| Rc::ptr_eq(l, d)));
        }
    }

    /// Número de oyentes apuntados (incluye los muertos aún no podados).
    pub fn len(&self) -> usize {
        self.list.borrow().len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.borrow().is_empty()
    }
}
