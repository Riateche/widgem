//! Timers: calls of widget handlers scheduled for a moment in time.

use {
    crate::{event::ReceiverFn, tree::WidgetId},
    crossbeam_channel::{Receiver, Sender, TrySendError},
    std::{
        collections::{BTreeSet, HashMap},
        fmt::{self, Debug},
        sync::Arc,
        time::{Duration, Instant},
    },
    tracing::warn,
};

#[cfg(test)]
mod tests;

/// Maximum number of timer handles that can be dropped between two uses of the timers
/// of an application without losing track of them.
const DROPPED_TIMERS_CAPACITY: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct TimerId(u64);

/// A handle of a timer of a widget. Clones are handles of the same timer.
///
/// A timer is created by the functions of `SystemContext` (`add_timer`, `add_interval` etc.),
/// which is available to a widget through `Event::system`. The handle is used to change
/// the timer with the functions of `System` (`reset_timer`, `cancel_timer` etc.).
///
/// A timer that is waiting for its next tick keeps working even when all its handles
/// are dropped. A timer that is not waiting for a tick (it has been cancelled, or it has
/// ticked and it's not repeating) exists for as long as it has handles,
/// so it can be started again. All timers of a widget are removed when the widget
/// is removed.
#[derive(Debug, Clone)]
pub struct Timer(Arc<TimerHandle>);

struct TimerHandle {
    id: TimerId,
    /// Tells the timers of the application that the last handle is dropped.
    dropped: Sender<TimerId>,
}

impl Drop for TimerHandle {
    fn drop(&mut self) {
        match self.dropped.try_send(self.id) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                warn!("too many dropped timers, a timer is kept until its widget is removed");
            }
            Err(TrySendError::Disconnected(_)) => {
                warn!("timer is dropped after the application it belongs to");
            }
        }
    }
}

impl Debug for TimerHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.id.0)
    }
}

struct Entry {
    widget_id: WidgetId,
    /// Time between ticks of a repeating timer. For other timers, the time
    /// that the timer was created or last reset with.
    duration: Duration,
    is_repeating: bool,
    /// Time of the next tick. `None` if the timer is not waiting for a tick.
    deadline: Option<Instant>,
    /// Whether handles of the timer exist, as far as it's known.
    has_handles: bool,
    /// The pass in which the timer has ticked last (see `Timers::start_pass`).
    last_pass: u64,
    callback: Arc<ReceiverFn<()>>,
}

/// All timers of an application.
///
/// A change of a timer applies immediately: the ticks are not queued anywhere,
/// `pop_ready` decides what ticks by the state the timers have when it's called.
pub(crate) struct Timers {
    entries: HashMap<TimerId, Entry>,
    /// The timers that are waiting for a tick, the earliest tick first.
    queue: BTreeSet<(Instant, TimerId)>,
    by_widget: HashMap<WidgetId, Vec<TimerId>>,
    dropped_sender: Sender<TimerId>,
    /// Timers whose last handle has been dropped.
    dropped: Receiver<TimerId>,
    next_id: u64,
    /// Number of the current pass (see `start_pass`).
    pass: u64,
}

impl Timers {
    pub(crate) fn new() -> Self {
        Self::with_dropped_capacity(DROPPED_TIMERS_CAPACITY)
    }

    fn with_dropped_capacity(capacity: usize) -> Self {
        let (dropped_sender, dropped) = crossbeam_channel::bounded(capacity);
        Self {
            entries: HashMap::new(),
            queue: BTreeSet::new(),
            by_widget: HashMap::new(),
            dropped_sender,
            dropped,
            next_id: 0,
            pass: 0,
        }
    }

    /// Creates a timer of the widget that ticks at `deadline`: `callback` is called
    /// on the widget. A repeating timer then ticks again every `duration`.
    pub(crate) fn add(
        &mut self,
        widget_id: WidgetId,
        deadline: Instant,
        duration: Duration,
        is_repeating: bool,
        callback: Arc<ReceiverFn<()>>,
    ) -> Timer {
        self.forget_dropped();
        let id = TimerId(self.next_id);
        self.next_id += 1;
        self.entries.insert(
            id,
            Entry {
                widget_id,
                duration,
                is_repeating,
                deadline: Some(deadline),
                has_handles: true,
                // No pass has this number: the first one is 1.
                last_pass: 0,
                callback,
            },
        );
        self.queue.insert((deadline, id));
        self.by_widget.entry(widget_id).or_default().push(id);
        Timer(Arc::new(TimerHandle {
            id,
            dropped: self.dropped_sender.clone(),
        }))
    }

    /// Makes the timer tick after its duration, counting from `now`.
    pub(crate) fn reset(&mut self, timer: &Timer, now: Instant) {
        self.update(timer, |entry| Some(now + entry.duration));
    }

    /// Makes the timer tick at `deadline`.
    pub(crate) fn reset_to(&mut self, timer: &Timer, deadline: Instant) {
        self.update(timer, |_| Some(deadline));
    }

    /// Changes the duration of the timer and makes it tick after the new duration,
    /// counting from `now`.
    pub(crate) fn set_interval(&mut self, timer: &Timer, duration: Duration, now: Instant) {
        self.update(timer, |entry| {
            entry.duration = duration;
            Some(now + duration)
        });
    }

    /// Makes the timer not tick until it's reset.
    pub(crate) fn cancel(&mut self, timer: &Timer) {
        self.update(timer, |_| None);
    }

    /// Removes all timers of the widget.
    pub(crate) fn remove_widget(&mut self, widget_id: WidgetId) {
        for id in self.by_widget.remove(&widget_id).unwrap_or_default() {
            if let Some(deadline) = self.entries.remove(&id).and_then(|entry| entry.deadline) {
                self.queue.remove(&(deadline, id));
            }
        }
    }

    /// Time of the earliest tick. `None` if no timer is waiting for a tick.
    pub(crate) fn next_deadline(&self) -> Option<Instant> {
        self.queue.first().map(|(deadline, _)| *deadline)
    }

    /// Starts a pass: a series of `pop_ready` calls in which each timer ticks
    /// at most once, so the series ends even if a timer is always ready
    /// (it has a zero interval, or its callback resets it to the current time).
    pub(crate) fn start_pass(&mut self) {
        self.pass += 1;
    }

    /// Makes a timer tick if the time of its tick is `now` or earlier: returns
    /// the widget and the callback that must be called on it. The timer with
    /// the earliest tick is chosen among those that have not ticked in this pass.
    ///
    /// A repeating timer is scheduled to tick again. The ticks that it has missed
    /// (their time is `now` or earlier as well) are skipped.
    pub(crate) fn pop_ready(&mut self, now: Instant) -> Option<(WidgetId, Arc<ReceiverFn<()>>)> {
        self.forget_dropped();
        let mut ticked = None;
        for &(deadline, id) in &self.queue {
            if deadline > now {
                break;
            }
            let Some(entry) = self.entries.get_mut(&id) else {
                continue;
            };
            if entry.last_pass == self.pass {
                continue;
            }
            entry.last_pass = self.pass;
            let new_deadline = if entry.is_repeating {
                let next = deadline + entry.duration;
                Some(if next > now {
                    next
                } else {
                    now + entry.duration
                })
            } else {
                None
            };
            entry.deadline = new_deadline;
            let is_needed = new_deadline.is_some() || entry.has_handles;
            let result = (entry.widget_id, entry.callback.clone());
            ticked = Some((id, deadline, new_deadline, is_needed, result));
            break;
        }
        let (id, deadline, new_deadline, is_needed, result) = ticked?;
        self.requeue(id, Some(deadline), new_deadline);
        if !is_needed {
            self.remove(id);
        }
        Some(result)
    }

    /// Number of timers that exist.
    #[cfg(test)]
    pub(crate) fn len(&mut self) -> usize {
        self.forget_dropped();
        self.entries.len()
    }

    /// Changes the timer of the handle, if it exists and belongs to these timers:
    /// `new_deadline` can change the timer and returns the time of its next tick.
    fn update(&mut self, timer: &Timer, new_deadline: impl FnOnce(&mut Entry) -> Option<Instant>) {
        self.forget_dropped();
        if !timer.0.dropped.same_channel(&self.dropped_sender) {
            warn!("timer belongs to another application, ignored");
            return;
        }
        let id = timer.0.id;
        let Some(entry) = self.entries.get_mut(&id) else {
            return;
        };
        let old_deadline = entry.deadline;
        let deadline = new_deadline(entry);
        entry.deadline = deadline;
        let is_needed = deadline.is_some() || entry.has_handles;
        self.requeue(id, old_deadline, deadline);
        if !is_needed {
            self.remove(id);
        }
    }

    /// Brings the queue up to date with a change of the time of the next tick
    /// of a timer.
    fn requeue(&mut self, id: TimerId, old: Option<Instant>, new: Option<Instant>) {
        if let Some(old) = old {
            self.queue.remove(&(old, id));
        }
        if let Some(new) = new {
            self.queue.insert((new, id));
        }
    }

    /// Takes note of the handles dropped since the previous call. Removes their timers
    /// that are not waiting for a tick.
    fn forget_dropped(&mut self) {
        while let Ok(id) = self.dropped.try_recv() {
            let Some(entry) = self.entries.get_mut(&id) else {
                continue;
            };
            entry.has_handles = false;
            if entry.deadline.is_none() {
                self.remove(id);
            }
        }
    }

    fn remove(&mut self, id: TimerId) {
        let Some(entry) = self.entries.remove(&id) else {
            return;
        };
        if let Some(deadline) = entry.deadline {
            self.queue.remove(&(deadline, id));
        }
        if let Some(ids) = self.by_widget.get_mut(&entry.widget_id) {
            ids.retain(|other| *other != id);
            if ids.is_empty() {
                self.by_widget.remove(&entry.widget_id);
            }
        }
    }
}

impl Debug for Timers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Timers")
            .field("len", &self.entries.len())
            .field("next_deadline", &self.next_deadline())
            .finish()
    }
}
