use {
    crate::macos::calibration::CalibrationData,
    anyhow::{Context as _, anyhow, bail, ensure},
    image::RgbaImage,
    objc2_application_services::{
        AXError, AXIsProcessTrustedWithOptions, AXUIElement, AXValue, AXValueType,
        kAXTrustedCheckOptionPrompt,
    },
    objc2_core_foundation::{
        CFArray, CFBoolean, CFDictionary, CFRetained, CFString, CFType, CGFloat, CGPoint, CGSize,
    },
    std::{
        ffi::c_void,
        mem::MaybeUninit,
        process::Command,
        ptr::NonNull,
        sync::{Arc, Mutex},
        thread::sleep,
        time::Duration,
    },
    tracing::{trace, warn},
};

pub(crate) mod calibration;

pub(crate) struct Context {
    calibration: Option<CalibrationData>,
}

// TODO: avoid iterating over all apps if only windows_by_pid is requested.
pub(crate) fn all_windows(context: &crate::Context) -> anyhow::Result<Vec<crate::Window>> {
    unsafe {
        // We could get the list of apps using `NSWorkspace::sharedWorkspace().runningApplications()`.
        // However, this list never updates because we're not running a macos event loop
        // in this process. The easiest fix is to query the list of apps in a new process.
        let output = Command::new("osascript")
            .args([
                "-e",
                "tell application \"System Events\" to get the unix id of every process",
            ])
            .output()?;
        ensure!(output.status.success(), "osascript failed: {:?}", output);
        let output = String::from_utf8(output.stdout).context("invalid osascript output")?;
        let mut all_windows = Vec::new();
        for pid in output.trim_ascii().split(", ") {
            let pid = pid.parse::<i32>().context("pid is not a number")?;
            match get_app_windows(pid, context) {
                Ok(windows) => all_windows.extend(windows),
                Err(err) => {
                    trace!("failed to get app windows for pid {:?}: {:?}", pid, err);
                }
            };
        }

        Ok(all_windows)
    }
}

impl Context {
    pub(crate) fn new() -> anyhow::Result<Self> {
        unsafe {
            let args =
                CFDictionary::from_slices(&[kAXTrustedCheckOptionPrompt], &[CFBoolean::new(true)]);
            let is_trusted = AXIsProcessTrustedWithOptions(Some(args.as_opaque()));
            if !is_trusted {
                bail!("process is not trusted");
            }
        }
        Ok(Self {
            calibration: calibration::load()?,
        })
    }

    pub(crate) fn active_window_id(&self) -> anyhow::Result<u32> {
        todo!("active_window_id")
    }
}

#[derive(Clone)]
pub(crate) struct Window {
    pid: u32,
    ui_element: CFRetained<AXUIElement>,
    has_title: Arc<Mutex<Option<bool>>>,
    xcap_window: Arc<Mutex<Option<xcap::Window>>>,
    context: crate::Context,
}

impl Window {
    pub(crate) fn pid(&self) -> anyhow::Result<u32> {
        Ok(self.pid)
    }

    /// The window id
    pub(crate) fn id(&self) -> anyhow::Result<u32> {
        Ok(self.xcap_window()?.id()?)
    }
    /// The window app name
    pub(crate) fn app_name(&self) -> anyhow::Result<String> {
        todo!("app_name")
    }
    /// The window title
    pub(crate) fn title(&self) -> anyhow::Result<String> {
        Ok(self
            .ui_element
            .attribute("AXTitle")?
            .context("no AXTitle attribute")?
            .downcast::<CFString>()
            .map_err(|_| anyhow!("title attribute is not string"))?
            .to_string())
    }

    fn has_title(&self) -> anyhow::Result<bool> {
        if let Some(v) = *self.has_title.lock().unwrap() {
            return Ok(v);
        }
        let window = self.xcap_window()?;
        let image = window.capture_image()?;
        // Heuristic: the window has a system frame if the corners are transparent.
        let has_title = image.get_pixel(0, 0).0[3] < 255;
        *self.has_title.lock().unwrap() = Some(has_title);
        Ok(has_title)
    }

    fn xcap_window(&self) -> anyhow::Result<xcap::Window> {
        if let Some(v) = &*self.xcap_window.lock().unwrap() {
            return Ok(v.clone());
        }
        // There is no way to convert between AXUIElement windows and Core Graphics
        // windows, so we have to try and find a window by position and size.
        let x = self.x()?;
        let y = self.y()?;
        let size_with_frame = self.outer_size()?;
        let mut matching_windows = Vec::new();
        for _attempt in 0..10 {
            for window in xcap::Window::all()? {
                if x == window.x()?
                    && y == window.y()?
                    && size_with_frame.width as u32 == window.width()?
                    && size_with_frame.height as u32 == window.height()?
                {
                    matching_windows.push(window);
                }
            }

            if matching_windows.len() == 1 {
                let window = matching_windows.remove(0);
                *self.xcap_window.lock().unwrap() = Some(window.clone());
                return Ok(window);
            } else if matching_windows.is_empty() {
                sleep(Duration::from_millis(100));
            } else {
                for window in matching_windows {
                    warn!(
                        "matching window: {:?} title={:?} app={:?}",
                        window.id(),
                        window.title(),
                        window.app_name()
                    );
                }
                bail!("multiple matching CG windows found");
            }
        }
        bail!("no matching CG windows found");
    }

    fn position(&self) -> anyhow::Result<CGPoint> {
        let value = self
            .ui_element
            .attribute("AXPosition")?
            .context("missing position attribute")?
            .downcast::<AXValue>()
            .map_err(|_| anyhow!("position attribute is not AXValue"))?;
        value.to_cg_point()
    }

    /// The window x coordinate.
    pub(crate) fn x(&self) -> anyhow::Result<i32> {
        Ok(self.position()?.x as i32)
    }

    /// The window x coordinate.
    pub(crate) fn y(&self) -> anyhow::Result<i32> {
        Ok(self.position()?.y as i32)
    }

    fn outer_size(&self) -> anyhow::Result<CGSize> {
        let value = self
            .ui_element
            .attribute("AXSize")?
            .context("missing position attribute")?
            .downcast::<AXValue>()
            .map_err(|_| anyhow!("position attribute is not AXValue"))?;
        value.to_cg_size()
    }

    /// The window inner pixel width.
    pub(crate) fn width(&self) -> anyhow::Result<u32> {
        Ok(self.outer_size()?.width as u32)
    }

    /// The window inner pixel height.
    pub(crate) fn height(&self) -> anyhow::Result<u32> {
        let title_offset_y = self.title_offset_y()?;
        Ok((self.outer_size()?.height as u32).saturating_sub(title_offset_y))
    }

    fn title_offset_y(&self) -> anyhow::Result<u32> {
        let value = if self.has_title()? {
            self.context
                .0
                .imp
                .calibration
                .as_ref()
                .map_or(0, |data| data.info.y.skip)
        } else {
            0
        };
        Ok(value)
    }

    pub(crate) fn is_minimized(&self) -> anyhow::Result<bool> {
        todo!("is_minimized")
    }

    pub(crate) fn is_maximized(&self) -> anyhow::Result<bool> {
        todo!("is_maximized")
    }

    pub(crate) fn capture_image(&self) -> anyhow::Result<RgbaImage> {
        let image = self.capture_image_without_calibration()?;
        calibration::adjust_image(&self.context, image)
    }

    fn capture_image_without_calibration(&self) -> anyhow::Result<RgbaImage> {
        let window = self.xcap_window()?;
        Ok(window.capture_image()?)
    }

    pub(crate) fn activate(&self) -> anyhow::Result<()> {
        todo!("activate")
    }

    /// Move the mouse pointer to the coordinates specified relative to the window's inner position.
    pub(crate) fn mouse_move(&self, x: i32, y: i32) -> anyhow::Result<()> {
        let title_offset_y = self.title_offset_y()?;
        let position = self.position()?;
        self.context.mouse_move_global(
            x + position.x as i32,
            y + position.y as i32 + title_offset_y as i32,
        )
    }

    pub(crate) fn minimize(&self) -> anyhow::Result<()> {
        todo!()
    }

    pub(crate) fn close(&self) -> anyhow::Result<()> {
        unsafe {
            if let Ok(Some(close_button)) = self.ui_element.attribute("AXCloseButton") {
                let r = close_button
                    .downcast::<AXUIElement>()
                    .map_err(|_| anyhow!("AXCloseButton attribute is not AXUIElement"))?
                    .perform_action(&CFString::from_static_str("AXPress"));
                if r != AXError::Success {
                    bail!("failed to perform AXPress: {}", ax_error_text(r));
                }
            } else {
                // Some windows support direct "Close" action
                let r = self
                    .ui_element
                    .perform_action(&CFString::from_static_str("AXClose"));
                if r != AXError::Success {
                    bail!("failed to perform AXClose: {}", ax_error_text(r));
                }
            }
        }
        Ok(())
    }

    /// Change the window's inner size to the specified values.
    pub(crate) fn resize(&self, width: i32, height: i32) -> anyhow::Result<()> {
        let title_offset_y = self.title_offset_y()?;
        unsafe {
            let mut new_size = CGSize {
                width: width as CGFloat,
                height: (height + title_offset_y as i32) as CGFloat,
            };
            let value = AXValue::new(
                AXValueType::CGSize,
                NonNull::new(&mut new_size as *mut CGSize as *mut c_void)
                    .expect("null pointer to stack value"),
            )
            .context("AXValue::new failed")?;
            let r = self
                .ui_element
                .set_attribute_value(&CFString::from_static_str("AXSize"), &value);
            if r != AXError::Success {
                bail!("failed to set AXSize: {}", ax_error_text(r));
            }
        }
        sleep(Duration::from_millis(100));
        Ok(())
    }
}

unsafe fn get_app_windows(
    pid: i32,
    context: &crate::Context,
) -> anyhow::Result<Vec<crate::Window>> {
    unsafe {
        let mut outputs = Vec::new();
        let app = AXUIElement::new_application(pid);
        let Some(windows) = app.attribute("AXWindows")? else {
            return Ok(Vec::new());
        };
        let windows = windows
            .downcast::<CFArray>()
            .map_err(|_| anyhow!("windows attribute is not array"))?;

        let num_windows = windows.len();
        for i in 0..num_windows {
            let window = CFRetained::<AXUIElement>::from_raw(
                NonNull::new(windows.value_at_index(i as isize) as *mut _).unwrap(),
            );
            outputs.push(crate::Window(Window {
                pid: pid as u32,
                ui_element: window,
                context: context.clone(),
                has_title: Arc::new(Mutex::new(None)),
                xcap_window: Arc::new(Mutex::new(None)),
            }));
        }
        Ok(outputs)
    }
}

pub trait AXValueExt {
    fn to_cg_point(&self) -> anyhow::Result<CGPoint>;
    fn to_cg_size(&self) -> anyhow::Result<CGSize>;
}

impl AXValueExt for AXValue {
    fn to_cg_point(&self) -> anyhow::Result<CGPoint> {
        unsafe {
            let mut output = MaybeUninit::<CGPoint>::uninit();
            let r = self.value(
                AXValueType::CGPoint,
                NonNull::new(output.as_mut_ptr() as *mut c_void)
                    .context("stack variable with 0 address")?,
            );
            if !r {
                bail!("value is not CGPoint");
            }
            Ok(output.assume_init())
        }
    }

    fn to_cg_size(&self) -> anyhow::Result<CGSize> {
        unsafe {
            let mut output = MaybeUninit::<CGSize>::uninit();
            let r = self.value(
                AXValueType::CGSize,
                NonNull::new(output.as_mut_ptr() as *mut c_void)
                    .context("stack variable with 0 address")?,
            );
            if !r {
                bail!("value is not CGSize");
            }
            Ok(output.assume_init())
        }
    }
}

pub trait AXUIElementExt {
    fn is_attribute_settable_safe(&self, name: &str) -> anyhow::Result<bool>;
    fn set_attribute(&self, name: &str, value: &CFType) -> anyhow::Result<()>;
    fn role(&self) -> anyhow::Result<String>;
    fn attribute_names(&self) -> anyhow::Result<Vec<String>>;
    fn action_names(&self) -> anyhow::Result<Vec<String>>;
    fn attribute(&self, name: &str) -> anyhow::Result<Option<CFRetained<CFType>>>;
    fn children(&self) -> anyhow::Result<Vec<CFRetained<AXUIElement>>>;
    fn print_debug_tree(&self) -> anyhow::Result<()>;
}

impl AXUIElementExt for AXUIElement {
    fn attribute(&self, name: &str) -> anyhow::Result<Option<CFRetained<CFType>>> {
        unsafe {
            let mut output = MaybeUninit::<*const CFType>::uninit();
            let r = self.copy_attribute_value(
                &CFString::from_str(name),
                NonNull::new(output.as_mut_ptr()).context("stack variable with 0 address")?,
            );
            if r != AXError::Success {
                if r == AXError::NoValue
                    || r == AXError::CannotComplete
                    || r == AXError::APIDisabled
                {
                    return Ok(None);
                }
                bail!("failed to get attribute {}: {}", name, ax_error_text(r));
            }
            Ok(Some(CFRetained::<CFType>::retain(
                NonNull::new(output.assume_init() as *mut CFType)
                    .context("stack variable with 0 address")?,
            )))
        }
    }

    fn is_attribute_settable_safe(&self, name: &str) -> anyhow::Result<bool> {
        let mut settable = 0u8;
        let r = unsafe {
            self.is_attribute_settable(
                &CFString::from_static_str("AXValue"),
                NonNull::new(&mut settable).unwrap(),
            )
        };
        if r != AXError::Success {
            bail!(
                "is_attribute_settable failed for {}: {}",
                name,
                ax_error_text(r)
            );
        }
        Ok(settable != 0)
    }

    fn set_attribute(&self, name: &str, value: &CFType) -> anyhow::Result<()> {
        unsafe {
            let r = self.set_attribute_value(&CFString::from_str(name), value);
            if r != AXError::Success {
                bail!("failed to set attribute {}: {}", name, ax_error_text(r));
            }
        }
        Ok(())
    }

    fn action_names(&self) -> anyhow::Result<Vec<String>> {
        unsafe {
            let mut output = MaybeUninit::<*const CFArray>::uninit();
            let r = self.copy_action_names(
                NonNull::new(output.as_mut_ptr()).context("stack variable with 0 address")?,
            );
            if r != AXError::Success {
                if r == AXError::NoValue
                    || r == AXError::CannotComplete
                    || r == AXError::APIDisabled
                {
                    return Ok(Vec::new());
                }
                bail!("failed to get action names: {}", ax_error_text(r));
            }
            let array = CFRetained::<CFArray>::retain(
                NonNull::new(output.assume_init() as *mut CFArray)
                    .context("stack variable with 0 address")?,
            );

            let mut output = Vec::new();
            let count = array.len();
            for i in 0..count {
                let name = CFRetained::<CFString>::from_raw(
                    NonNull::new(array.value_at_index(i as isize) as *mut _).unwrap(),
                );
                output.push(name.to_string());
            }
            Ok(output)
        }
    }

    fn attribute_names(&self) -> anyhow::Result<Vec<String>> {
        unsafe {
            let mut output = MaybeUninit::<*const CFArray>::uninit();
            let r = self.copy_attribute_names(
                NonNull::new(output.as_mut_ptr()).context("stack variable with 0 address")?,
            );
            if r != AXError::Success {
                if r == AXError::NoValue
                    || r == AXError::CannotComplete
                    || r == AXError::APIDisabled
                {
                    return Ok(Vec::new());
                }
                bail!("failed to get attribute names: {}", ax_error_text(r));
            }
            let array = CFRetained::<CFArray>::retain(
                NonNull::new(output.assume_init() as *mut CFArray)
                    .context("stack variable with 0 address")?,
            );

            let mut output = Vec::new();
            let count = array.len();
            for i in 0..count {
                let name = CFRetained::<CFString>::from_raw(
                    NonNull::new(array.value_at_index(i as isize) as *mut _).unwrap(),
                );
                output.push(name.to_string());
            }
            Ok(output)
        }
    }

    fn role(&self) -> anyhow::Result<String> {
        let r = self
            .attribute("AXRole")?
            .context("missing AXRole attribute")?
            .downcast_ref::<CFString>()
            .context("AXRole is not CFString")?
            .to_string();
        Ok(r)
    }

    fn children(&self) -> anyhow::Result<Vec<CFRetained<AXUIElement>>> {
        let Some(children) = self.attribute("AXChildren")? else {
            return Ok(Vec::new());
        };
        let children = children
            .downcast::<CFArray>()
            .map_err(|_| anyhow!("AXChildren attribute is not array"))?;

        let num_children = children.len();
        let mut outputs = Vec::new();
        for i in 0..num_children {
            let child = unsafe {
                CFRetained::<AXUIElement>::retain(
                    NonNull::new(children.value_at_index(i as isize) as *mut _)
                        .context("null pointer in AXChildren")?,
                )
            };
            outputs.push(child);
        }
        Ok(outputs)
    }

    fn print_debug_tree(&self) -> anyhow::Result<()> {
        walk_element_inner(self, 0)
    }
}

fn walk_element_inner(element: &AXUIElement, level: usize) -> anyhow::Result<()> {
    let offset = " ".repeat(level * 2);
    println!("{}Actions: {:?}", offset, element.action_names()?);
    for name in element.attribute_names()? {
        let Ok(Some(value)) = element.attribute(&name) else {
            continue;
        };
        println!(
            "{}{} = {}",
            offset,
            name,
            format!("{value:?}").replace('\n', "")
        );
    }
    for (i, child) in element.children()?.into_iter().enumerate() {
        println!("\n{offset}  #{i}");
        walk_element_inner(&child, level + 1)?;
    }
    Ok(())
}

fn ax_error_text(error: AXError) -> String {
    match error {
        AXError::APIDisabled => "APIDisabled".into(),
        AXError::ActionUnsupported => "ActionUnsupported".into(),
        AXError::AttributeUnsupported => "AttributeUnsupported".into(),
        AXError::CannotComplete => "CannotComplete".into(),
        AXError::Failure => "Failure".into(),
        AXError::IllegalArgument => "IllegalArgument".into(),
        AXError::InvalidUIElement => "InvalidUIElement".into(),
        AXError::InvalidUIElementObserver => "InvalidUIElementObserver".into(),
        AXError::NoValue => "NoValue".into(),
        AXError::NotEnoughPrecision => "NotEnoughPrecision".into(),
        AXError::NotImplemented => "NotImplemented".into(),
        AXError::NotificationAlreadyRegistered => "NotificationAlreadyRegistered".into(),
        AXError::NotificationNotRegistered => "NotificationNotRegistered".into(),
        AXError::NotificationUnsupported => "NotificationUnsupported".into(),
        AXError::ParameterizedAttributeUnsupported => "ParameterizedAttributeUnsupported".into(),
        AXError::Success => "Success".into(),
        _ => format!("unknown error {}", error.0),
    }
}

pub trait WindowExt {
    fn ui_element(&self) -> CFRetained<AXUIElement>;
}

impl WindowExt for crate::Window {
    fn ui_element(&self) -> CFRetained<AXUIElement> {
        self.0.ui_element.clone()
    }
}
