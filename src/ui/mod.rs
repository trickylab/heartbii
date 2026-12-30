//! The windows of the app, in AppKit. Views are placed by hand in flipped views.

pub mod agents;
pub mod panel;

use crate::types::{Mode, Snapshot};
use agents::List;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;
use objc2_foundation::{NSArray, NSNotification, NSObject, NSPoint, NSRect, NSSize, NSString};
use tao::event_loop::EventLoopProxy;

/// Everything that reaches the event loop from outside it.
#[derive(Debug)]
pub enum Msg {
    Menu(tray_icon::menu::MenuEvent),
    /// A left click on the menu bar icon.
    Icon,
    /// A finished look at the agents, and the version of the agent list it was made with.
    Seen(u64, Snapshot),
    Mode(Mode),
    Lid(bool),
    Display(bool),
    Idle(u64),
    Floor(u8),
    Agent(usize, bool),
    Edit,
    Quit,
    PanelClosed,
    /// Something in the Agents window.
    List(agents::List),
}

const MODE: isize = 1;
const LID: isize = 2;
const DISPLAY: isize = 3;
const IDLE: isize = 4;
const FLOOR: isize = 5;
const EDIT: isize = 6;
const QUIT: isize = 7;
const FILTER: isize = 8;
const NEW: isize = 9;
const SAVE: isize = 10;
const CANCEL: isize = 11;
const REMOVE: isize = 12;
const CHOOSE: isize = 13;
const SEARCH: isize = 14;
/// Plus the index of the agent.
const AGENT: isize = 100;

pub const MODES: [(Mode, &str); 3] = [
    (Mode::Off, "Off"),
    (Mode::Always, "Always"),
    (Mode::Agents, "Agents"),
];

define_class!(
    /// Turns what the user does in a view into a `Msg`. The tag says which control it was.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "HeartbiiTarget"]
    #[ivars = EventLoopProxy<Msg>]
    pub struct Target;

    impl Target {
        #[unsafe(method(fire:))]
        fn fire(&self, sender: &NSControl) {
            let on = || sender.downcast_ref::<NSSwitch>().is_some_and(|s| s.state() == NSControlStateValueOn);
            let msg = match sender.tag() {
                MODE => {
                    let picked = sender.downcast_ref::<NSSegmentedControl>().map_or(0, |s| s.selectedSegment());
                    Msg::Mode(MODES[picked.clamp(0, 2) as usize].0)
                }
                LID => Msg::Lid(on()),
                DISPLAY => Msg::Display(on()),
                IDLE => Msg::Idle(sender.doubleValue().round() as u64),
                FLOOR => Msg::Floor((sender.doubleValue() / 5.0).round() as u8 * 5),
                EDIT => Msg::Edit,
                QUIT => Msg::Quit,
                FILTER | SEARCH => Msg::List(List::Search),
                NEW => Msg::List(List::New),
                SAVE => Msg::List(List::Save),
                CANCEL => Msg::List(List::Cancel),
                REMOVE => Msg::List(List::Remove),
                CHOOSE => Msg::List(List::Choose),
                tag if tag >= AGENT => Msg::Agent((tag - AGENT) as usize, on()),
                _ => return,
            };
            self.send(msg);
        }
    }

    unsafe impl NSObjectProtocol for Target {}

    unsafe impl NSPopoverDelegate for Target {
        #[unsafe(method(popoverDidClose:))]
        fn popover_did_close(&self, _: &NSNotification) {
            self.send(Msg::PanelClosed);
        }
    }
);

impl Target {
    pub fn new(proxy: EventLoopProxy<Msg>, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(proxy);
        unsafe { msg_send![super(this), init] }
    }

    fn send(&self, msg: Msg) {
        let _ = self.ivars().send_event(msg);
    }
}

define_class!(
    /// A view whose y axis points down, like the layout code.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "HeartbiiFlipped"]
    struct Flipped;

    impl Flipped {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }
    }
);

struct PulseLook {
    beat: std::cell::Cell<bool>,
    color: std::cell::RefCell<Retained<NSColor>>,
}

define_class!(
    /// The pulse line of the menu bar icon, larger and in color.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "HeartbiiPulse"]
    #[ivars = PulseLook]
    struct Pulse;

    impl Pulse {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw(&self, _: NSRect) {
            let scale = self.bounds().size.width / crate::icon::W as f64;
            let line = if self.ivars().beat.get() { crate::icon::BEAT } else { crate::icon::REST };
            let path = NSBezierPath::bezierPath();
            for (i, (x, y)) in line.iter().enumerate() {
                let point = NSPoint::new(*x as f64 * scale, *y as f64 * scale);
                if i == 0 {
                    path.moveToPoint(point);
                } else {
                    path.lineToPoint(point);
                }
            }
            path.setLineWidth(2.0 * crate::icon::R as f64 * scale);
            path.setLineCapStyle(NSLineCapStyle::Round);
            path.setLineJoinStyle(NSLineJoinStyle::Round);
            self.ivars().color.borrow().setStroke();
            path.stroke();
        }
    }
);

impl Pulse {
    fn set(&self, beat: bool, color: Retained<NSColor>) {
        self.ivars().beat.set(beat);
        self.ivars().color.replace(color);
        self.setNeedsDisplay(true);
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

/// Adds controls to one flipped view.
struct Page<'a> {
    view: Retained<NSView>,
    target: &'a Target,
    mtm: MainThreadMarker,
}

impl<'a> Page<'a> {
    fn new(w: f64, h: f64, target: &'a Target, mtm: MainThreadMarker) -> Page<'a> {
        let view: Retained<Flipped> =
            unsafe { msg_send![Flipped::alloc(mtm), initWithFrame: rect(0.0, 0.0, w, h)] };
        Page {
            view: view.into_super(),
            target,
            mtm,
        }
    }

    /// Puts `view` at `x`, centered in the row that starts at `y`.
    fn put(&self, view: &NSView, x: f64, y: f64, w: f64, row: f64) {
        let h = view.intrinsicContentSize().height;
        let h = if h > 0.0 { h } else { view.frame().size.height };
        view.setFrame(view.frameForAlignmentRect(rect(x, y + ((row - h) / 2.0).round(), w, h)));
        self.view.addSubview(view);
    }

    fn text(&self, s: &str, x: f64, y: f64, w: f64, row: f64, size: f64) -> Retained<NSTextField> {
        let label = NSTextField::labelWithString(&NSString::from_str(s), self.mtm);
        label.setFont(Some(&font(size, false)));
        label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        self.put(&label, x, y, w, row);
        label
    }

    fn title(&self, s: &str, x: f64, y: f64, w: f64, row: f64, size: f64) -> Retained<NSTextField> {
        let label = self.text(s, x, y, w, row, size);
        label.setFont(Some(&font(size, true)));
        label
    }

    /// Secondary text.
    fn note(
        &self,
        s: &str,
        x: f64,
        y: f64,
        w: f64,
        row: f64,
        right: bool,
    ) -> Retained<NSTextField> {
        let label = self.text(s, x, y, w, row, 12.0);
        label.setTextColor(Some(&NSColor::secondaryLabelColor()));
        if right {
            label.setAlignment(NSTextAlignment::Right);
        }
        label
    }

    /// A switch that ends at `right`. `name` is what VoiceOver reads.
    fn switch(
        &self,
        name: &str,
        on: bool,
        tag: isize,
        right: f64,
        y: f64,
        row: f64,
    ) -> Retained<NSSwitch> {
        let switch = NSSwitch::new(self.mtm);
        switch.setControlSize(NSControlSize::Mini);
        set_on(&switch, on);
        self.wire(&switch, tag, name);
        let w = switch.intrinsicContentSize().width;
        // A mini switch draws 36 points wide in the middle of a wider frame.
        self.put(&switch, right - (w + w.min(36.0)) / 2.0, y, w, row);
        switch
    }

    fn button(&self, s: &str, tag: isize, r: NSRect, small: bool) -> Retained<NSButton> {
        let title = NSString::from_str(s);
        let button =
            unsafe { NSButton::buttonWithTitle_target_action(&title, None, None, self.mtm) };
        button.setBezelStyle(NSBezelStyle::Push);
        if small {
            button.setControlSize(NSControlSize::Small);
            button.setFont(Some(&font(11.0, false)));
        }
        self.wire(&button, tag, s);
        self.put(&button, r.origin.x, r.origin.y, r.size.width, r.size.height);
        button
    }

    fn segments(
        &self,
        labels: &[&str],
        picked: isize,
        tag: isize,
        name: &str,
        r: NSRect,
    ) -> Retained<NSSegmentedControl> {
        let labels: Vec<_> = labels.iter().map(|s| NSString::from_str(s)).collect();
        let control = unsafe {
            NSSegmentedControl::segmentedControlWithLabels_trackingMode_target_action(
                &NSArray::from_retained_slice(&labels),
                NSSegmentSwitchTracking::SelectOne,
                None,
                None,
                self.mtm,
            )
        };
        control.setSegmentDistribution(NSSegmentDistribution::FillEqually);
        control.setSelectedSegment(picked);
        self.wire(&control, tag, name);
        self.put(
            &control,
            r.origin.x,
            r.origin.y,
            r.size.width,
            r.size.height,
        );
        control
    }

    fn slider(
        &self,
        name: &str,
        value: f64,
        (min, max): (f64, f64),
        tag: isize,
        r: NSRect,
    ) -> Retained<NSSlider> {
        let slider = unsafe {
            NSSlider::sliderWithValue_minValue_maxValue_target_action(
                value, min, max, None, None, self.mtm,
            )
        };
        slider.setControlSize(NSControlSize::Small);
        self.wire(&slider, tag, name);
        self.put(&slider, r.origin.x, r.origin.y, r.size.width, r.size.height);
        slider
    }

    /// A filled box with round corners.
    fn fill(&self, r: NSRect, radius: f64, color: &NSColor) -> Retained<NSBox> {
        let fill = NSBox::new(self.mtm);
        fill.setBoxType(NSBoxType::Custom);
        fill.setTitlePosition(NSTitlePosition::NoTitle);
        fill.setBorderWidth(0.0);
        fill.setCornerRadius(radius);
        fill.setFillColor(color);
        fill.setFrame(r);
        self.view.addSubview(&fill);
        fill
    }

    fn line(&self, x: f64, y: f64, w: f64) {
        self.fill(rect(x, y, w, 1.0), 0.0, &NSColor::separatorColor());
    }

    fn dot(&self, x: f64, y: f64, row: f64) -> Retained<NSBox> {
        self.fill(
            rect(x, y + (row - 8.0) / 2.0, 8.0, 8.0),
            4.0,
            &NSColor::tertiaryLabelColor(),
        )
    }

    fn pulse(&self, r: NSRect) -> Retained<Pulse> {
        let look = PulseLook {
            beat: false.into(),
            color: NSColor::secondaryLabelColor().into(),
        };
        let pulse: Retained<Pulse> =
            unsafe { msg_send![super(Pulse::alloc(self.mtm).set_ivars(look)), initWithFrame: r] };
        self.view.addSubview(&pulse);
        pulse
    }

    fn wire(&self, control: &NSControl, tag: isize, name: &str) {
        let target: &AnyObject = self.target;
        unsafe {
            control.setTarget(Some(target));
            control.setAction(Some(sel!(fire:)));
            let _: () = msg_send![control, setAccessibilityLabel: &*NSString::from_str(name)];
        }
        control.setTag(tag);
    }
}

fn font(size: f64, bold: bool) -> Retained<NSFont> {
    let weight = unsafe {
        if bold {
            NSFontWeightSemibold
        } else {
            NSFontWeightRegular
        }
    };
    NSFont::monospacedDigitSystemFontOfSize_weight(size, weight)
}

fn set_on(switch: &NSSwitch, on: bool) {
    let state = if on {
        NSControlStateValueOn
    } else {
        NSControlStateValueOff
    };
    if switch.state() != state {
        switch.setState(state);
    }
}

fn set_text(label: &NSTextField, s: &str) {
    label.setStringValue(&NSString::from_str(s));
}

/// Draws `view` into a PNG file, for a look at the layout. It also works on a locked screen.
#[cfg(debug_assertions)]
pub fn shot(view: &NSView, path: &str) {
    let Some(rep) = view.bitmapImageRepForCachingDisplayInRect(view.bounds()) else {
        return;
    };
    view.cacheDisplayInRect_toBitmapImageRep(view.bounds(), &rep);
    let options = objc2_foundation::NSDictionary::new();
    if let Some(png) =
        unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &options) }
    {
        let _ = std::fs::write(path, png.to_vec());
    }
}
