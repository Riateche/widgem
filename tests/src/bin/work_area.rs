use {
    itertools::Itertools,
    widgem::{
        MonitorExt,
        declarative::{
            app::App,
            build_context::BuildContext,
            build_output::BuildOutput,
            event::Event,
            widget::{Build, TypeMismatch, UpdateFlags, Widget, WidgetBox, WidgetCommon},
        },
    },
};

/// Prints the work areas of the monitors and quits the application
/// when it's added to the tree.
#[derive(Debug, Clone, Default)]
struct Root {
    common: WidgetCommon,
}

impl Build for Root {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(BuildOutput::new())
    }
}

impl Widget for Root {
    fn update(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let Self { common } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        Ok(self.common.update(common))
    }

    fn added(&mut self, mut event: Event<'_, ()>) -> anyhow::Result<()> {
        let rects = event
            .system()
            .available_monitors()
            .into_iter()
            .map(|monitor| monitor.work_area())
            .map(|rect| {
                (
                    rect.left().to_i32(),
                    rect.top().to_i32(),
                    rect.size_x().to_i32(),
                    rect.size_y().to_i32(),
                )
            })
            .collect_vec();
        println!("{:?}", rects);
        event.system().exit(0);
        Ok(())
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }

    fn common(&self) -> &WidgetCommon {
        &self.common
    }

    fn common_mut(&mut self) -> &mut WidgetCommon {
        &mut self.common
    }
}

fn main() {
    App::run(Root::default()).unwrap();
}
