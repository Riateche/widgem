use {
    crate::logic::{Mode, TesterLogic},
    anyhow::Context as _,
    derive_more::Debug,
    itertools::Itertools,
    std::{
        collections::VecDeque,
        io::{BufRead, BufReader, Read},
        process::Child,
        sync::{Arc, Mutex},
        thread::{self, sleep},
        time::Duration,
    },
    strum::IntoEnumIterator,
    tracing::{info, warn},
    widgem::{
        Pixmap,
        declarative::{
            build_context::BuildContext,
            build_output::BuildOutput,
            event::{Event, EventEmitter, Handler},
            input::{MouseLeaveEvent, MouseMoveEvent, WidgetWithMouseEvents},
            property::Property,
            style::{
                WidgetWithItemStyle, WidgetWithLayoutStyle, WidgetWithStyle, values::SizePolicy,
            },
            widget::{Build, Widget, WidgetArc, WidgetCommon},
            widgets::{Block, Button, Image, Label, ScrollArea, Window},
        },
        types::LpxSuffix,
    },
};

/// Maximum number of lines of the test output that are displayed.
const MAX_TEST_OUTPUT_LINES: usize = 20;
/// Interval between checks of the state of the running test process.
const TEST_POLL_INTERVAL: Duration = Duration::from_millis(100);
/// Preferred height of the area that shows the snapshot, in logical pixels.
const SNAPSHOT_AREA_HEIGHT: i32 = 300;
/// Preferred height of the area that shows the test output, in logical pixels.
const TEST_OUTPUT_AREA_HEIGHT: i32 = 150;

/// The root widget: a window for running tests and reviewing their snapshots.
#[derive(Debug, Clone, Widget)]
#[skip(new)]
pub struct TesterUi {
    #[debug(skip)]
    tester_logic: TesterLogic,
    /// The image of the current snapshot in the current mode.
    /// It's updated by `update_pixmap` after each change of `tester_logic`.
    pixmap: Option<Pixmap>,
    coords: String,
    image_scale: f32,
    /// The test process started by the "Run test" or "Run all tests" button.
    /// The handle is shared with the threads that read its output and monitor completion.
    #[debug(skip)]
    running_test: Option<Arc<Mutex<Child>>>,
    test_output: VecDeque<String>,
    /// Whether the user has closed the window.
    closed: bool,
    #[debug(skip)]
    common: WidgetCommon,
}

// TODO: translate
fn mode_ui_name(mode: Mode) -> &'static str {
    match mode {
        Mode::New => "New",
        Mode::Confirmed => "Confirmed",
        Mode::DiffWithConfirmed => "Diff with confirmed",
        Mode::DiffWithPreviousConfirmed => "Diff with previous confirmed",
    }
}

impl TesterUi {
    pub fn new(tester_logic: TesterLogic) -> Self {
        let mut this = TesterUi {
            tester_logic,
            pixmap: None,
            coords: String::new(),
            image_scale: 1.0,
            running_test: None,
            test_output: VecDeque::new(),
            closed: false,
            common: WidgetCommon::default(),
        };
        this.update_pixmap();
        this
    }

    /// Loads the image of the current snapshot. Must be called after each change
    /// of `tester_logic`.
    fn update_pixmap(&mut self) {
        self.pixmap = match self.tester_logic.pixmap() {
            Ok(pixmap) => pixmap,
            Err(error) => {
                warn!(?error, "failed to load snapshot");
                None
            }
        };
    }

    /// Returns a handler that changes the state of the tester with `action`.
    fn logic_action(
        action: impl Fn(&mut TesterLogic) + Send + Sync + 'static,
    ) -> impl Handler<Self, ()> {
        move |this: &mut Self, _event: Event<'_, ()>| {
            action(&mut this.tester_logic);
            this.update_pixmap();
            Ok(())
        }
    }

    fn close_requested(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.closed = true;
        Ok(())
    }

    fn refresh_triggered(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        let result = self.tester_logic.refresh();
        self.update_pixmap();
        result
    }

    fn approve_triggered(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        let result = self.tester_logic.approve();
        self.update_pixmap();
        result
    }

    fn run_test_subject_triggered(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.tester_logic.run_test_subject()
    }

    fn stop_triggered(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        let Some(running_test) = &self.running_test else {
            return Ok(());
        };
        match running_test.lock().unwrap().kill() {
            Ok(()) => info!("child kill succeeded"),
            Err(err) => warn!(?err, "child kill failed"),
        }
        Ok(())
    }

    fn pointer_moved(&mut self, event: Event<'_, Option<(i32, i32)>>) -> anyhow::Result<()> {
        self.coords = match event.data() {
            Some((x, y)) => format!("X: {x}; Y: {y}"),
            None => String::new(),
        };
        Ok(())
    }

    fn push_test_output(&mut self, line: String) {
        self.test_output.push_back(line);
        while self.test_output.len() > MAX_TEST_OUTPUT_LINES {
            self.test_output.pop_front();
        }
    }

    fn test_output_received(&mut self, event: Event<'_, String>) -> anyhow::Result<()> {
        self.push_test_output(event.into_data());
        Ok(())
    }

    fn run_test(&mut self, all: bool, mut event: Event<'_, ()>) -> anyhow::Result<()> {
        if self.running_test.is_some() {
            return Ok(());
        }
        self.test_output.clear();
        let mut child = self.tester_logic.run_test(all)?;
        self.push_test_output(format!("test started (pid: {:?})", child.id()));
        let output = EventEmitter::new().with_handler(event.system(), Self::test_output_received);
        let finished = EventEmitter::new().with_handler(event.system(), Self::test_finished);
        let stdout = child.stdout.take().context("missing stdout")?;
        let stdout_output = output.clone();
        thread::spawn(move || forward_output(stdout, stdout_output));
        let stderr = child.stderr.take().context("missing stderr")?;
        let stderr_output = output.clone();
        thread::spawn(move || forward_output(stderr, stderr_output));

        let child = Arc::new(Mutex::new(child));
        self.running_test = Some(Arc::clone(&child));
        thread::spawn(move || {
            let message = loop {
                match child.lock().unwrap().try_wait() {
                    Ok(Some(status)) => {
                        break format!(
                            "process finished with status {}",
                            if let Some(code) = status.code() {
                                code.to_string()
                            } else {
                                format!("{:?}", status)
                            }
                        );
                    }
                    Ok(None) => {}
                    Err(err) => break format!("error while checking process status: {:?}", err),
                }
                sleep(TEST_POLL_INTERVAL);
            };
            output.emit(message);
            finished.emit(());
        });
        Ok(())
    }

    fn test_finished(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.running_test = None;
        let result = self.tester_logic.refresh();
        println!("test finished");
        let ok = self.tester_logic.go_to_first_unconfirmed_snapshot_in_test();
        if !ok && self.tester_logic.tests().has_unconfirmed_snapshots() {
            self.tester_logic.go_to_first_test_case();
            self.tester_logic.go_to_next_unconfirmed_snapshot();
        }
        if self.tester_logic.is_mode_allowed(Mode::New)
            && self.tester_logic.mode() == Mode::Confirmed
        {
            self.tester_logic.set_mode(Mode::New);
        }
        self.update_pixmap();
        result
    }
}

/// Creates a block that arranges `widgets` in a single row, in this order.
fn row(widgets: impl IntoIterator<Item = WidgetArc>) -> anyhow::Result<Block> {
    let mut block = Block::horizontal();
    for (index, widget) in widgets.into_iter().enumerate() {
        block = block.with_child(index, widget)?;
    }
    Ok(block)
}

impl Build for TesterUi {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let mut output = BuildOutput::new();
        if self.closed {
            return Ok(output);
        }
        let logic = &self.tester_logic;
        let has_test_case = logic.current_test_case_name().is_some();
        let is_test_running = self.running_test.is_some();
        // Content of the first and the second column of the window.
        let label = |text: &str, row| {
            Label::new(text)
                .with_grid_column(1)
                .with_grid_row(row)
                .arc()
        };
        let value = |text: String, row| {
            Label::new(text)
                .with_grid_column(2)
                .with_grid_row(row)
                .arc()
        };
        let buttons = |buttons: Vec<WidgetArc>, row_index| {
            anyhow::Ok(
                row(buttons)?
                    .with_grid_column(2)
                    .with_grid_row(row_index)
                    .arc(),
            )
        };

        // Children of the window in the order of the keyboard focus.
        let mut items = Vec::new();
        let mut current_row = 1;

        let test_case_name = logic
            .current_test_case_name()
            .and_then(|name| {
                Some(format!(
                    "({}/{}) {:?}",
                    logic.current_test_case_index()? + 1,
                    logic.tests().num_tests(),
                    name
                ))
            })
            .unwrap_or_else(|| "none".into());
        items.push(label("Test:", current_row));
        items.push(value(test_case_name, current_row));
        current_row += 1;

        let test_buttons = vec![
            Button::new("First test")
                .with_enabled(logic.tests().num_tests() > 0)
                .on_triggered(ctx, Self::logic_action(TesterLogic::go_to_first_test_case))
                .arc(),
            Button::new("Previous test")
                .with_enabled(logic.has_previous_test_case())
                .on_triggered(
                    ctx,
                    Self::logic_action(TesterLogic::go_to_previous_test_case),
                )
                .arc(),
            Button::new("Next test")
                .with_enabled(logic.has_next_test_case())
                .on_triggered(ctx, Self::logic_action(TesterLogic::go_to_next_test_case))
                .arc(),
            Button::new("Last test")
                .with_enabled(logic.tests().num_tests() > 0)
                .on_triggered(ctx, Self::logic_action(TesterLogic::go_to_last_test_case))
                .arc(),
            Button::new("Refresh list")
                .on_triggered(ctx, Self::refresh_triggered)
                .arc(),
        ];
        items.push(buttons(test_buttons, current_row)?);
        current_row += 1;

        let run_buttons = vec![
            Button::new("Run test subject")
                .with_enabled(has_test_case)
                .on_triggered(ctx, Self::run_test_subject_triggered)
                .arc(),
            Button::new("Run test")
                .with_enabled(has_test_case && !is_test_running)
                .on_triggered(ctx, |this: &mut Self, event: Event<'_, ()>| {
                    this.run_test(false, event)
                })
                .arc(),
            Button::new("Run all tests")
                .with_enabled(!is_test_running)
                .on_triggered(ctx, |this: &mut Self, event: Event<'_, ()>| {
                    this.run_test(true, event)
                })
                .arc(),
            Button::new("Stop")
                .with_enabled(is_test_running)
                .on_triggered(ctx, Self::stop_triggered)
                .arc(),
        ];
        items.push(buttons(run_buttons, current_row)?);
        current_row += 1;

        let snapshot_name = match logic.mode() {
            Mode::New | Mode::DiffWithConfirmed | Mode::DiffWithPreviousConfirmed => {
                logic.unconfirmed_description()
            }
            Mode::Confirmed => logic.confirmed_description(),
        }
        .and_then(|description| {
            let index = logic.current_snapshot_index()?;
            Some(format!(
                "({}/{}) {:?}",
                index,
                logic.num_current_snapshots(),
                description
            ))
        })
        .unwrap_or_else(|| "none".into());
        items.push(label("Snapshot:", current_row));
        items.push(value(snapshot_name, current_row));
        current_row += 1;

        let snapshot_buttons = vec![
            Button::new("Previous snapshot")
                .with_enabled(logic.has_previous_snapshot())
                .on_triggered(
                    ctx,
                    Self::logic_action(TesterLogic::go_to_previous_snapshot),
                )
                .arc(),
            Button::new("Next snapshot")
                .with_enabled(logic.has_next_snapshot())
                .on_triggered(ctx, Self::logic_action(TesterLogic::go_to_next_snapshot))
                .arc(),
        ];
        items.push(buttons(snapshot_buttons, current_row)?);
        current_row += 1;

        // TODO: radio buttons
        let mode_buttons = Mode::iter()
            .map(|mode| {
                let star = if logic.mode() == mode { "* " } else { "" };
                Button::new(format!("{}{}", star, mode_ui_name(mode)))
                    .with_enabled(logic.is_mode_allowed(mode))
                    .on_triggered(ctx, Self::logic_action(move |logic| logic.set_mode(mode)))
                    .arc()
            })
            .collect();
        items.push(label("Display mode:", current_row));
        items.push(buttons(mode_buttons, current_row)?);
        current_row += 1;

        let snapshot_size = if let Some(pixmap) = &self.pixmap {
            format!(
                "{} x {}",
                pixmap.size_x().to_i32(),
                pixmap.size_y().to_i32(),
            )
        } else {
            String::new()
        };
        items.push(label("Snapshot size:", current_row));
        items.push(value(snapshot_size, current_row));
        current_row += 1;

        let mut zoom_buttons = [1., 2., 4., 8.]
            .into_iter()
            .map(|scale| {
                let star = if self.image_scale == scale { "* " } else { "" };
                Button::new(format!("{}{}%", star, scale * 100.))
                    .on_triggered(ctx, move |this: &mut Self, _event: Event<'_, ()>| {
                        this.image_scale = scale;
                        Ok(())
                    })
                    .arc()
            })
            .collect_vec();
        zoom_buttons.push(Label::new(&self.coords).arc());
        items.push(label("Zoom:", current_row));
        items.push(buttons(zoom_buttons, current_row)?);
        current_row += 1;

        let action_buttons = vec![
            Button::new("Approve")
                .with_enabled(logic.has_unconfirmed())
                .on_triggered(ctx, Self::approve_triggered)
                .arc(),
            Button::new("Skip snapshot")
                .with_enabled(logic.has_unconfirmed() && logic.has_next_unconfirmed_snapshot())
                .on_triggered(
                    ctx,
                    Self::logic_action(|logic| {
                        logic.go_to_next_unconfirmed_snapshot();
                    }),
                )
                .arc(),
            Button::new("Skip test")
                .with_enabled(
                    logic.has_unconfirmed() && logic.has_next_unconfirmed_snapshot_in_next_tests(),
                )
                .on_triggered(
                    ctx,
                    Self::logic_action(|logic| {
                        logic.go_to_next_unconfirmed_snapshot_in_next_tests();
                    }),
                )
                .arc(),
        ];
        items.push(label("Actions:", current_row));
        items.push(buttons(action_buttons, current_row)?);
        current_row += 1;

        let snapshot_view = SnapshotView::new(self.pixmap.clone(), self.image_scale)
            .on_pointer_moved(ctx, Self::pointer_moved);
        let snapshot_area = ScrollArea::new(
            Block::new()
                .with_style("background: #55c080; padding: 2px")
                .with_child(0, snapshot_view.arc())?
                .arc(),
        )
        .with_height(SNAPSHOT_AREA_HEIGHT.lpx())
        .with_size_policy_x(SizePolicy::Expanding)
        .with_size_policy_y(SizePolicy::Expanding)
        .with_grid_column(2)
        .with_grid_row(current_row);
        items.push(snapshot_area.arc());
        current_row += 1;

        let unconfirmed_count = logic.tests().unconfirmed_snapshot_count();
        let unconfirmed_text = if unconfirmed_count > 0 {
            format!("Unconfirmed snapshots remaining: {}", unconfirmed_count)
        } else {
            "No unconfirmed snapshots.".into()
        };
        items.push(value(unconfirmed_text, current_row));
        current_row += 1;

        let test_output = ScrollArea::new(Label::new(self.test_output.iter().join("\n")).arc())
            .with_height(TEST_OUTPUT_AREA_HEIGHT.lpx())
            .with_size_policy_x(SizePolicy::Expanding)
            .with_size_policy_y(SizePolicy::Expanding)
            .with_grid_column(2)
            .with_grid_row(current_row);
        items.push(label("Test output:", current_row));
        items.push(test_output.arc());

        let mut window = Window::new("widgem snapshot review")
            .with_default_padding()
            .on_close_requested(ctx, Self::close_requested);
        for (index, item) in items.into_iter().enumerate() {
            window = window.with_child(index, item)?;
        }
        output = output.with_child("window", window.arc())?;
        Ok(output)
    }
}

/// Displays a snapshot with a zoom and reports the pixel of the snapshot
/// that the mouse pointer is over.
#[derive(Debug, Clone, Widget)]
struct SnapshotView {
    #[property(required)]
    pixmap: Property<Option<Pixmap>>,
    /// Number of logical pixels that a pixel of the snapshot takes.
    #[property(required)]
    zoom: Property<f32>,
    /// Emitted with the position of the mouse pointer in the snapshot, in pixels
    /// of the snapshot, when it moves over the snapshot, and with `None` when it leaves it.
    #[debug(skip)]
    pointer_moved: EventEmitter<Option<(i32, i32)>>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl SnapshotView {
    fn image_mouse_move(&mut self, event: Event<'_, MouseMoveEvent>) -> anyhow::Result<()> {
        // The zoom is applied to the image, so it's not included in the style of this widget.
        let Some(style) = event.style() else {
            return Ok(());
        };
        let scale = style.inherited().total_scale() * self.zoom();
        let pos = event.data().pos();
        self.pointer_moved.emit(Some((
            pos.x().div_f32_round(scale).to_i32(),
            pos.y().div_f32_round(scale).to_i32(),
        )));
        Ok(())
    }

    fn image_mouse_leave(&mut self, _event: Event<'_, MouseLeaveEvent>) -> anyhow::Result<()> {
        self.pointer_moved.emit(None);
        Ok(())
    }
}

impl Build for SnapshotView {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let image = match self.pixmap() {
            Some(pixmap) => Image::new(pixmap.clone()),
            None => Image::from_style(),
        };
        Ok(image
            .with_zoom(self.zoom())
            .after_mouse_move(ctx, Self::image_mouse_move)
            .after_mouse_leave(ctx, Self::image_mouse_leave)
            .arc()
            .into())
    }
}

/// Emits `emitter` with each line of `output` until the output is closed.
fn forward_output(output: impl Read, emitter: EventEmitter<String>) {
    let reader = BufReader::new(output);
    for line in reader.lines() {
        match line {
            Ok(line) => emitter.emit(line),
            Err(err) => {
                warn!(?err, "error while reading child output");
            }
        }
    }
}
