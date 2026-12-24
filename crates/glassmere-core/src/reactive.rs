//! Optional reactive state: values that know what was derived from them.
//!
//! Ordinary Rust state stays the default; nothing in the framework asks for a
//! store. This is for a value derived from several others, expensive to
//! produce and read in several places, where a hand-written cache and its
//! invalidation rules would rot.
//!
//! A [`Signal`] holds a value. A [`Memo`] derives one and records what it read
//! while doing so. Changing a signal marks its dependents, transitively, and a
//! memo recomputes when next read, not when the change happened. The recorded
//! reads are also the dependency graph the inspector shows.

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};

pub(crate) use declaration::declaring;

#[cfg(feature = "std")]
mod declaration {
    use alloc::string::String;
    use alloc::vec::Vec;
    use core::cell::RefCell;

    /// The view declaring on this thread, if one is: whether a refused write
    /// panics, and the messages of the writes it refused.
    struct Declaration {
        panics: bool,
        refused: Vec<String>,
    }

    std::thread_local! {
        static DECLARATION: RefCell<Option<Declaration>> = const { RefCell::new(None) };
    }

    /// Runs a view's declaration with writes to signals refused, and returns
    /// what they tried to write, for the context to report as misuses.
    pub(crate) fn declaring<R>(panics: bool, declare: impl FnOnce() -> R) -> (R, Vec<String>) {
        /// Puts back the declaration that was running before this one, even when
        /// the view panics.
        struct Restore(Option<Declaration>);
        impl Drop for Restore {
            fn drop(&mut self) {
                DECLARATION.with(|declaration| *declaration.borrow_mut() = self.0.take());
            }
        }
        let outer = DECLARATION.with(|declaration| {
            declaration.replace(Some(Declaration {
                panics,
                refused: Vec::new(),
            }))
        });
        let restore = Restore(outer);
        let value = declare();
        let refused = DECLARATION.with(|declaration| {
            declaration
                .borrow_mut()
                .as_mut()
                .map(|declaration| core::mem::take(&mut declaration.refused))
                .unwrap_or_default()
        });
        drop(restore);
        (value, refused)
    }

    /// Whether a write may go ahead. Inside a declaration it may not: a debug
    /// build panics with the message, a release build keeps it for `declaring`.
    pub(super) fn allows(message: impl FnOnce() -> String) -> bool {
        DECLARATION.with(|declaration| {
            let mut declaration = declaration.borrow_mut();
            let Some(Declaration { panics, refused }) = declaration.as_mut() else {
                return true;
            };
            let message = message();
            assert!(!*panics, "{message}");
            refused.push(message);
            false
        })
    }
}

/// Without `std` there is no thread-local to hold the messages, so the
/// declaration is a flag and a count, and the misuse reported is the count. It
/// is one flag for the whole program, which suits a UI that runs on one thread.
#[cfg(not(feature = "std"))]
mod declaration {
    use alloc::format;
    use alloc::string::String;
    use alloc::vec::Vec;
    use core::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

    const IDLE: u8 = 0;
    const REFUSING: u8 = 1;
    const PANICKING: u8 = 2;

    static MODE: AtomicU8 = AtomicU8::new(IDLE);
    static REFUSED: AtomicUsize = AtomicUsize::new(0);

    /// Runs a view's declaration with writes to signals refused, and returns
    /// what they tried to write, for the context to report as misuses.
    pub(crate) fn declaring<R>(panics: bool, declare: impl FnOnce() -> R) -> (R, Vec<String>) {
        /// Puts back the declaration that was running before this one, even when
        /// the view panics.
        struct Restore(u8, usize);
        impl Drop for Restore {
            fn drop(&mut self) {
                MODE.store(self.0, Ordering::Relaxed);
                REFUSED.store(self.1, Ordering::Relaxed);
            }
        }
        #[cfg(test)]
        let _serial = serial::enter();
        let mode = if panics { PANICKING } else { REFUSING };
        let restore = Restore(
            MODE.swap(mode, Ordering::Relaxed),
            REFUSED.swap(0, Ordering::Relaxed),
        );
        let value = declare();
        let refused = REFUSED.load(Ordering::Relaxed);
        drop(restore);
        let report = (refused > 0).then(|| {
            format!(
                "{refused} state write(s) were made while a view was declaring; a view reads state and `update` writes it"
            )
        });
        (value, report.into_iter().collect())
    }

    /// Whether a write may go ahead. Inside a declaration it may not: a debug
    /// build panics with the message, a release build counts the refusal.
    pub(super) fn allows(message: impl FnOnce() -> String) -> bool {
        #[cfg(test)]
        let _serial = serial::enter();
        match MODE.load(Ordering::Relaxed) {
            IDLE => true,
            PANICKING => panic!("{}", message()),
            _ => {
                REFUSED.fetch_add(1, Ordering::Relaxed);
                false
            }
        }
    }

    /// The flag is one for the whole program, which is right for a UI on one
    /// thread and wrong for a test harness that runs tests on many. In a test
    /// build a declaration therefore holds this lock for as long as it runs,
    /// and a write outside any declaration takes it for the instant it
    /// checks the flag, so one test's declaration never refuses another
    /// test's write. The flag and the count are the ones a program uses.
    #[cfg(test)]
    mod serial {
        use core::cell::{Cell, RefCell};
        use std::sync::{Mutex, MutexGuard};

        static LOCK: Mutex<()> = Mutex::new(());

        std::thread_local! {
            static DEPTH: Cell<usize> = const { Cell::new(0) };
            static HELD: RefCell<Option<MutexGuard<'static, ()>>> = const { RefCell::new(None) };
        }

        /// Holds the lock, once per thread however deeply it is entered.
        pub(super) struct Entered;

        pub(super) fn enter() -> Entered {
            DEPTH.with(|depth| {
                if depth.get() == 0 {
                    let guard = LOCK
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    HELD.with(|held| *held.borrow_mut() = Some(guard));
                }
                depth.set(depth.get() + 1);
            });
            Entered
        }

        impl Drop for Entered {
            fn drop(&mut self) {
                DEPTH.with(|depth| {
                    depth.set(depth.get() - 1);
                    if depth.get() == 0 {
                        HELD.with(|held| held.borrow_mut().take());
                    }
                });
            }
        }
    }
}

/// What a value in a [`Store`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum StateKind {
    /// Held, and changed from outside.
    Signal,
    /// Derived, and recomputed when what it read has changed.
    Memo,
}

/// One value in the graph, as [`Store::graph`] reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct GraphNode {
    /// The name the value was created with, which the inspector shows.
    pub name: String,
    /// Whether the value is a signal or a memo.
    pub kind: StateKind,
    /// Bumps whenever the value changes, which for a memo means whenever it
    /// recomputes.
    pub version: u64,
    /// The store version at that change, so the newest is the largest.
    pub changed_at: u64,
    /// A memo whose inputs have moved and which has not been read since.
    pub dirty: bool,
    /// What it read when it last computed, as positions in this graph.
    pub inputs: Vec<usize>,
}

struct Slot {
    name: String,
    kind: StateKind,
    version: u64,
    changed_at: u64,
    dirty: bool,
    computing: bool,
    inputs: BTreeSet<usize>,
    dependents: BTreeSet<usize>,
}

#[derive(Default)]
struct Inner {
    /// The values a handle still exists for, under ids never used again, so
    /// the order of the ids is the order of creation.
    slots: RefCell<BTreeMap<usize, Slot>>,
    next: Cell<usize>,
    /// The memos computing right now, innermost last, each collecting what
    /// it reads.
    tracking: RefCell<Vec<(usize, BTreeSet<usize>)>>,
    version: Cell<u64>,
}

impl Inner {
    fn add(&self, name: String, kind: StateKind) -> usize {
        let id = self.next.get();
        self.next.set(id + 1);
        let slot = Slot {
            name,
            kind,
            version: 0,
            changed_at: self.version.get(),
            // A memo has not computed yet, so the first read must.
            dirty: kind == StateKind::Memo,
            computing: false,
            inputs: BTreeSet::new(),
            dependents: BTreeSet::new(),
        };
        self.slots.borrow_mut().insert(id, slot);
        id
    }

    /// Takes out a value nothing holds a handle on, and every edge to it.
    fn remove(&self, id: usize) {
        let mut slots = self.slots.borrow_mut();
        let Some(removed) = slots.remove(&id) else {
            return;
        };
        for input in removed.inputs {
            if let Some(input) = slots.get_mut(&input) {
                input.dependents.remove(&id);
            }
        }
        for dependent in removed.dependents {
            if let Some(dependent) = slots.get_mut(&dependent) {
                dependent.inputs.remove(&id);
            }
        }
    }

    fn slot(slots: &mut BTreeMap<usize, Slot>, id: usize) -> &mut Slot {
        slots
            .get_mut(&id)
            .expect("a value with a handle has a slot")
    }

    /// Notes that the memo now computing read this value.
    fn record_read(&self, id: usize) {
        if let Some((_, reads)) = self.tracking.borrow_mut().last_mut() {
            reads.insert(id);
        }
    }

    /// A value changed: everything derived from it is out of date, however
    /// far down the chain.
    fn changed(&self, id: usize) {
        let version = self.version.get() + 1;
        self.version.set(version);
        let mut stack = {
            let mut slots = self.slots.borrow_mut();
            let slot = Self::slot(&mut slots, id);
            slot.version += 1;
            slot.changed_at = version;
            slot.dependents.iter().copied().collect::<Vec<_>>()
        };
        while let Some(next) = stack.pop() {
            let mut slots = self.slots.borrow_mut();
            let slot = Self::slot(&mut slots, next);
            if slot.dirty {
                continue;
            }
            slot.dirty = true;
            stack.extend(slot.dependents.iter().copied());
        }
    }

    /// A memo that writes would make what others read depend on when they
    /// read it, so it is a mistake rather than a policy: a debug build
    /// panics, and a release build drops the write and logs it. A view that
    /// writes a signal is the same mistake, reported through its declaration.
    /// Returns whether the write may go ahead.
    fn may_write(&self, id: usize) -> bool {
        let computing = self.tracking.borrow().last().map(|(id, _)| *id);
        if let Some(computing) = computing {
            let name = self.slots.borrow()[&computing].name.clone();
            let message =
                format!("`{name}` changed state while it was computing; a memo may only read");
            if cfg!(debug_assertions) {
                panic!("{message}");
            }
            tracing::error!(target: "glassmere::diagnostics", "{message}");
            return false;
        }
        self.declaration_allows(id)
    }

    /// Inside a declaration a write is refused: a debug build panics, and a
    /// release build drops it and hands the message to the declaration, which
    /// reports it as a misuse.
    fn declaration_allows(&self, id: usize) -> bool {
        declaration::allows(|| {
            let name = self.slots.borrow()[&id].name.clone();
            format!(
                "`{name}` was written while a view was declaring; a view reads state and `update` writes it"
            )
        })
    }

    /// A cycle has no value to fall back on, so it panics in every build.
    fn begin(&self, id: usize) {
        {
            let mut slots = self.slots.borrow_mut();
            let slot = Self::slot(&mut slots, id);
            assert!(
                !slot.computing,
                "reactive cycle: `{}` is derived from itself",
                slot.name
            );
            slot.computing = true;
            // The reads are recorded again, so the old edges go.
            for input in core::mem::take(&mut slot.inputs) {
                Self::slot(&mut slots, input).dependents.remove(&id);
            }
        }
        self.tracking.borrow_mut().push((id, BTreeSet::new()));
    }

    /// A computation that panicked: the memo stays out of date, so the next
    /// read computes it again, and it is no longer computing.
    fn abandon(&self, id: usize) {
        self.tracking.borrow_mut().pop();
        Self::slot(&mut self.slots.borrow_mut(), id).computing = false;
    }

    fn end(&self, id: usize) {
        let (_, mut inputs) = self.tracking.borrow_mut().pop().expect("a tracking frame");
        let mut slots = self.slots.borrow_mut();
        // What was read and then dropped during the computation is gone.
        inputs.retain(|input| {
            let input = slots.get_mut(input);
            input.map(|input| input.dependents.insert(id)).is_some()
        });
        let version = self.version.get();
        let slot = Self::slot(&mut slots, id);
        slot.inputs = inputs;
        slot.version += 1;
        slot.changed_at = version;
        slot.dirty = false;
        slot.computing = false;
    }

    fn dirty(&self, id: usize) -> bool {
        self.slots.borrow()[&id].dirty
    }

    fn version_of(&self, id: usize) -> u64 {
        self.slots.borrow()[&id].version
    }
}

/// Undoes `begin` when the computation unwinds, for a host that catches the
/// panic and goes on.
struct Abandon<'a>(&'a Inner, usize);

impl Drop for Abandon<'_> {
    fn drop(&mut self) {
        self.0.abandon(self.1);
    }
}

/// What the handles on one value share. The last of them to go takes the value
/// out of its store.
struct Held<T> {
    cell: RefCell<T>,
    _slot: Leaving,
}

/// Apart from [`Held`], so that handles need no `Drop` bound on their type.
struct Leaving {
    store: Rc<Inner>,
    id: usize,
}

impl Drop for Leaving {
    fn drop(&mut self) {
        self.store.remove(self.id);
    }
}

impl<T> core::ops::Deref for Held<T> {
    type Target = RefCell<T>;

    fn deref(&self) -> &RefCell<T> {
        &self.cell
    }
}

impl Inner {
    fn hold<T>(self: &Rc<Self>, id: usize, value: T) -> Rc<Held<T>> {
        Rc::new(Held {
            cell: RefCell::new(value),
            _slot: Leaving {
                store: self.clone(),
                id,
            },
        })
    }
}

/// Holds reactive values and the edges between them. Cloning shares it.
#[derive(Clone, Default)]
pub struct Store(Rc<Inner>);

impl core::fmt::Debug for Store {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Store")
            .field("version", &self.version())
            .finish_non_exhaustive()
    }
}

impl Store {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A held value. The name is what the inspector shows.
    pub fn signal<T>(&self, name: impl Into<String>, value: T) -> Signal<T> {
        let id = self.0.add(name.into(), StateKind::Signal);
        Signal {
            id,
            store: self.0.clone(),
            value: self.0.hold(id, value),
        }
    }

    /// A derived value. `compute` reads signals and other memos; what it
    /// reads is recorded as it runs, so a branch that reads nothing this
    /// time depends on nothing this time. Only reads from this store are
    /// recorded: a change in another store does not mark the memo.
    pub fn memo<T>(
        &self,
        name: impl Into<String>,
        compute: impl FnMut() -> T + 'static,
    ) -> Memo<T> {
        let id = self.0.add(name.into(), StateKind::Memo);
        Memo {
            id,
            store: self.0.clone(),
            state: self.0.hold(
                id,
                MemoState {
                    value: None,
                    compute: Box::new(compute),
                },
            ),
        }
    }

    /// Bumps on every change to a signal, so a view can ask in one
    /// comparison whether anything at all has moved. It also passes straight
    /// to `Ui::memo` as the state of a subtree.
    #[must_use]
    pub fn version(&self) -> u64 {
        self.0.version.get()
    }

    /// Every value a handle still exists for, in the order they were created,
    /// with what each one read when it last computed.
    #[must_use]
    pub fn graph(&self) -> Vec<GraphNode> {
        let slots = self.0.slots.borrow();
        let ids: Vec<usize> = slots.keys().copied().collect();
        slots
            .values()
            .map(|slot| GraphNode {
                name: slot.name.clone(),
                kind: slot.kind,
                version: slot.version,
                changed_at: slot.changed_at,
                dirty: slot.dirty,
                inputs: slot
                    .inputs
                    .iter()
                    .filter_map(|input| ids.binary_search(input).ok())
                    .collect(),
            })
            .collect()
    }
}

/// A held value. Cloning it gives another handle on the same value.
pub struct Signal<T> {
    id: usize,
    store: Rc<Inner>,
    value: Rc<Held<T>>,
}

impl<T> core::fmt::Debug for Signal<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Signal")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        Self {
            id: self.id,
            store: self.store.clone(),
            value: self.value.clone(),
        }
    }
}

impl<T> Signal<T> {
    /// Reads without cloning, and records the read.
    pub fn with<R>(&self, read: impl FnOnce(&T) -> R) -> R {
        self.store.record_read(self.id);
        read(&self.value.borrow())
    }

    /// A clone of the value, recording the read for the memo that is
    /// computing, if one is.
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.with(T::clone)
    }

    /// Writing the value it already holds changes nothing and marks nothing,
    /// so writing back what was read costs nothing. A view and a memo may not
    /// write at all, the same value included.
    pub fn set(&self, value: T)
    where
        T: PartialEq,
    {
        if !self.store.may_write(self.id) || *self.value.borrow() == value {
            return;
        }
        *self.value.borrow_mut() = value;
        self.store.changed(self.id);
    }

    /// Changes in place, for a value too large to rebuild or not worth
    /// comparing. Always counts as a change.
    pub fn update(&self, change: impl FnOnce(&mut T)) {
        if !self.store.may_write(self.id) {
            return;
        }
        change(&mut self.value.borrow_mut());
        self.store.changed(self.id);
    }

    /// Bumps on every change. Hashable state for `Ui::memo`.
    #[must_use]
    pub fn version(&self) -> u64 {
        self.store.version_of(self.id)
    }
}

struct MemoState<T> {
    value: Option<T>,
    compute: Box<dyn FnMut() -> T>,
}

/// A derived value, recomputed when read after something it read has
/// changed. Cloning it gives another handle on the same value.
pub struct Memo<T> {
    id: usize,
    store: Rc<Inner>,
    state: Rc<Held<MemoState<T>>>,
}

impl<T> core::fmt::Debug for Memo<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Memo")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl<T> Clone for Memo<T> {
    fn clone(&self) -> Self {
        Self {
            id: self.id,
            store: self.store.clone(),
            state: self.state.clone(),
        }
    }
}

impl<T> Memo<T> {
    /// Reads without cloning, computing first if it is out of date.
    ///
    /// # Panics
    ///
    /// Panics if the memo holds no value after it has computed, which would be
    /// a bug in this crate.
    pub fn with<R>(&self, read: impl FnOnce(&T) -> R) -> R {
        self.refresh();
        self.store.record_read(self.id);
        read(
            self.state
                .borrow()
                .value
                .as_ref()
                .expect("a memo holds a value once it has computed"),
        )
    }

    /// A clone of the value, computing it first if it has not been computed or
    /// what it read has changed.
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.with(T::clone)
    }

    /// Bumps whenever it recomputes, which is what makes it hashable state
    /// for `Ui::memo`. Computes first, so it answers about the value now.
    #[must_use]
    pub fn version(&self) -> u64 {
        self.refresh();
        self.store.version_of(self.id)
    }

    fn refresh(&self) {
        if !self.store.dirty(self.id) {
            return;
        }
        self.store.begin(self.id);
        let abandon = Abandon(&self.store, self.id);
        let value = (self.state.borrow_mut().compute)();
        core::mem::forget(abandon);
        self.state.borrow_mut().value = Some(value);
        self.store.end(self.id);
    }
}

/// Text a label can show and follow: a [`Signal`] or a [`Memo`] of a
/// `String`. `Ui::bound_label` keeps one in the tree, and a change to it
/// reaches the label without the view running again.
pub trait TextSource {
    /// Differs from the last answer whenever the text may have changed. A
    /// memo computes first, so this answers about the text now.
    fn version(&self) -> u64;
    /// The text now.
    fn text(&self) -> String;
}

impl TextSource for Signal<String> {
    fn version(&self) -> u64 {
        Signal::version(self)
    }

    fn text(&self) -> String {
        self.get()
    }
}

impl TextSource for Memo<String> {
    fn version(&self) -> u64 {
        Memo::version(self)
    }

    fn text(&self) -> String {
        self.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_whose_last_handle_is_gone_leaves_the_graph() {
        let store = Store::new();
        let list = Rc::new(RefCell::new(Vec::new()));
        list.borrow_mut().push(store.signal("row", 1u32));
        let kept = store.signal("kept", 2u32);
        let (rows, other) = (list.clone(), kept.clone());
        let sum = store.memo("sum", move || {
            rows.borrow().iter().map(Signal::get).sum::<u32>() + other.get()
        });
        assert_eq!(sum.get(), 3);
        let second = list.borrow()[0].clone();
        list.borrow_mut().clear();
        assert_eq!(store.graph().len(), 3, "a clone still holds the row");
        drop(second);
        let graph = store.graph();
        assert_eq!(graph.len(), 2);
        assert_eq!(graph[1].inputs, [0], "positions in this graph");
        kept.set(5);
        assert_eq!(sum.get(), 5);
        drop(sum);
        assert_eq!(store.graph().len(), 1);
        kept.set(6);
    }

    /// A store with a signal, a memo over it and a count of computations.
    fn counted() -> (Store, Signal<u32>, Memo<u32>, Rc<Cell<u32>>) {
        let store = Store::new();
        let signal = store.signal("count", 1u32);
        let runs = Rc::new(Cell::new(0));
        let (read, counter) = (signal.clone(), runs.clone());
        let memo = store.memo("doubled", move || {
            counter.set(counter.get() + 1);
            read.get() * 2
        });
        (store, signal, memo, runs)
    }

    #[test]
    fn a_memo_computes_once_until_what_it_read_changes() {
        let (_, signal, memo, runs) = counted();
        assert_eq!(runs.get(), 0, "nothing computes before it is read");
        assert_eq!(memo.get(), 2);
        assert_eq!(memo.get(), 2);
        assert_eq!(runs.get(), 1);
        signal.set(5);
        assert_eq!(runs.get(), 1, "a change marks; the read computes");
        assert_eq!(memo.get(), 10);
        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn writing_the_same_value_changes_nothing() {
        let (store, signal, memo, runs) = counted();
        assert_eq!(memo.get(), 2);
        let version = store.version();
        signal.set(1);
        assert_eq!(store.version(), version);
        assert_eq!(memo.get(), 2);
        assert_eq!(runs.get(), 1);
        signal.update(|count| *count += 0);
        assert_ne!(store.version(), version, "an update always counts");
        assert_eq!(memo.get(), 2);
        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn a_change_reaches_the_far_end_of_a_chain_and_a_shared_input_computes_once() {
        let store = Store::new();
        let first = store.signal("first", 2u32);
        let second = store.signal("second", 3u32);
        let runs = Rc::new(Cell::new(0));
        let (a, b, counter) = (first.clone(), second.clone(), runs.clone());
        let sum = store.memo("sum", move || {
            counter.set(counter.get() + 1);
            a.get() + b.get()
        });
        let (left, right) = (sum.clone(), sum.clone());
        let label = store.memo("label", move || format!("{}", left.get()));
        let doubled = store.memo("doubled", move || right.get() * 2);
        assert_eq!(label.get(), "5");
        assert_eq!(doubled.get(), 10);
        assert_eq!(
            runs.get(),
            1,
            "both read the same memo, which computed once"
        );
        first.set(10);
        assert_eq!(label.get(), "13");
        assert_eq!(doubled.get(), 26);
        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn a_branch_that_was_not_taken_is_not_depended_on() {
        let store = Store::new();
        let use_left = store.signal("use_left", true);
        let left = store.signal("left", 1u32);
        let right = store.signal("right", 100u32);
        let (switch, a, b) = (use_left.clone(), left.clone(), right.clone());
        let runs = Rc::new(Cell::new(0));
        let counter = runs.clone();
        let chosen = store.memo("chosen", move || {
            counter.set(counter.get() + 1);
            if switch.get() { a.get() } else { b.get() }
        });
        assert_eq!(chosen.get(), 1);
        // The other side was not read, so changing it means nothing.
        right.set(200);
        assert_eq!(chosen.get(), 1);
        assert_eq!(runs.get(), 1);
        use_left.set(false);
        assert_eq!(chosen.get(), 200);
        // Now it is the left side that means nothing.
        left.set(50);
        assert_eq!(chosen.get(), 200);
        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn the_graph_names_the_values_their_edges_and_what_moved_last() {
        let store = Store::new();
        let width = store.signal("width", 4u32);
        let height = store.signal("height", 5u32);
        let (a, b) = (width.clone(), height.clone());
        let area = store.memo("area", move || a.get() * b.get());
        let read = area.clone();
        let caption = store.memo("caption", move || format!("{} sq", read.get()));
        assert_eq!(caption.get(), "20 sq");
        let graph = store.graph();
        let names: Vec<&str> = graph.iter().map(|node| node.name.as_str()).collect();
        assert_eq!(names, ["width", "height", "area", "caption"]);
        assert_eq!(graph[2].kind, StateKind::Memo);
        assert_eq!(graph[2].inputs, [0, 1], "area read both signals");
        assert_eq!(graph[3].inputs, [2], "the caption read the area");
        assert!(graph.iter().all(|node| !node.dirty));
        height.set(6);
        let graph = store.graph();
        assert_eq!(graph[1].changed_at, store.version());
        assert!(graph[2].dirty && graph[3].dirty, "both are out of date");
        assert_eq!(caption.get(), "24 sq");
        assert!(store.graph().iter().all(|node| !node.dirty));
    }

    #[test]
    #[should_panic(expected = "reactive cycle: `loop` is derived from itself")]
    fn a_memo_that_reads_itself_says_so() {
        let store = Store::new();
        let hold: Rc<RefCell<Option<Memo<u32>>>> = Rc::new(RefCell::new(None));
        let read = hold.clone();
        let looping = store.memo("loop", move || {
            read.borrow()
                .as_ref()
                .map_or(0, |memo: &Memo<u32>| memo.get())
                + 1
        });
        *hold.borrow_mut() = Some(looping.clone());
        looping.get();
    }

    #[test]
    #[cfg_attr(
        debug_assertions,
        should_panic(expected = "`writer` changed state while it was computing")
    )]
    fn a_memo_that_writes_says_so() {
        let store = Store::new();
        let signal = store.signal("count", 1u32);
        let write = signal.clone();
        let writer = store.memo("writer", move || {
            write.set(2);
            0u32
        });
        writer.get();
        // A release build drops the write.
        assert_eq!(signal.get(), 1);
    }

    /// What a host that catches a panic leaves behind: the store has to work
    /// as if the computation had never started.
    #[test]
    fn a_memo_that_panicked_while_computing_leaves_the_store_usable() {
        use std::panic::{AssertUnwindSafe, catch_unwind};
        let store = Store::new();
        let signal = store.signal("count", 0u32);
        let read = signal.clone();
        let inner = store.memo("inner", move || {
            let count = read.get();
            assert!(count > 0, "nothing to count");
            count * 2
        });
        let nested = inner.clone();
        let outer = store.memo("outer", move || nested.get() + 1);
        for memo in [&inner, &outer] {
            let panic = catch_unwind(AssertUnwindSafe(|| memo.get())).unwrap_err();
            assert_eq!(panic.downcast_ref::<&str>(), Some(&"nothing to count"));
        }
        // Not a cycle, which the computing flag left set would claim.
        let panic = catch_unwind(AssertUnwindSafe(|| outer.get())).unwrap_err();
        assert_eq!(panic.downcast_ref::<&str>(), Some(&"nothing to count"));
        // Not a write inside a computation, which a frame left on the stack
        // would claim; and it reaches what is derived from it.
        signal.set(2);
        assert_eq!(signal.get(), 2);
        assert_eq!(outer.get(), 5);
        assert!(store.graph().iter().all(|node| !node.dirty));
        assert_eq!(store.graph()[2].inputs, [1]);
    }
}
