//! The Agents window: a list with search on the left, an edit form on the right.

use super::panel::{activity, dot_color};
use super::*;
use crate::config;
use crate::types::{AgentCfg, Config};
use objc2::rc::Allocated;
use objc2::runtime::{ProtocolObject, Sel};
use objc2_foundation::{ns_string, NSIndexSet, NSURL};
use std::cell::{Cell, RefCell};

const W: f64 = 720.0;
const H: f64 = 520.0;
/// Width of the list.
const LIST: f64 = 330.0;
const ROW: f64 = 30.0;

/// What the user does in this window.
#[derive(Debug)]
pub enum List {
    /// The search text or the filter changed. The next update reads them.
    Search,
    Pick(usize),
    New,
    Typed,
    Save,
    Cancel,
    Remove,
    Choose,
    Chosen(Vec<String>),
    /// The button picked in a sheet, counted from 0.
    Answer(isize),
    AskClose,
    Closed,
}

pub enum Outcome {
    Same,
    /// The agent list changed; `removed` is the index of a deleted agent.
    Changed {
        removed: Option<usize>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Filter {
    All,
    Here,
    On,
}

const FILTERS: [(Filter, &str); 3] = [
    (Filter::All, "All"),
    (Filter::Here, "On this Mac"),
    (Filter::On, "On"),
];

#[derive(Debug, Clone, PartialEq)]
enum Line {
    Group(&'static str),
    Agent {
        index: usize,
        name: String,
        state: String,
        busy: bool,
        on: bool,
    },
}

impl Line {
    fn index(&self) -> Option<usize> {
        match self {
            Line::Agent { index, .. } => Some(*index),
            Line::Group(_) => None,
        }
    }
}

/// The list: agents on this Mac first, and in each group the working ones first, then by name.
fn lines(
    cfg: &Config,
    snap: Option<&Snapshot>,
    here: &[bool],
    query: &str,
    filter: Filter,
) -> Vec<Line> {
    let query = query.trim().to_lowercase();
    let hit = |agent: &AgentCfg| {
        let process = agent.process.as_deref().unwrap_or_default();
        agent.name.to_lowercase().contains(&query) || process.to_lowercase().contains(&query)
    };
    let mut out = Vec::new();
    for (title, wanted) in [("On this Mac", true), ("Not found", false)] {
        let mut group: Vec<Line> = Vec::new();
        for (index, agent) in cfg.agent.iter().enumerate() {
            let is_here = here.get(index).copied().unwrap_or(false);
            let kept = filter != Filter::On || agent.enabled;
            if is_here != wanted || !kept || (filter == Filter::Here && !is_here) || !hit(agent) {
                continue;
            }
            let (busy, state) = activity(
                agent.enabled,
                snap.and_then(|s| s.agents.get(index)),
                cfg.idle_minutes,
            );
            // The group title says it already.
            let state = if is_here { state } else { String::new() };
            group.push(Line::Agent {
                index,
                name: agent.name.clone(),
                state,
                busy,
                on: agent.enabled,
            });
        }
        group.sort_by_key(|line| match line {
            Line::Agent { busy, name, .. } => (!busy, name.to_lowercase()),
            Line::Group(_) => (false, String::new()),
        });
        if !group.is_empty() {
            out.push(Line::Group(title));
            out.append(&mut group);
        }
    }
    out
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Form {
    name: String,
    /// One path in each line.
    watch: String,
    process: String,
}

impl Form {
    fn of(agent: &AgentCfg) -> Form {
        Form {
            name: agent.name.clone(),
            watch: agent.watch.join("\n"),
            process: agent.process.clone().unwrap_or_default(),
        }
    }

    /// The agent this form describes, or what is wrong with it. `index` is the agent being edited.
    fn check(&self, cfg: &Config, index: Option<usize>) -> Result<AgentCfg, String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err("Enter a name.".into());
        }
        let taken = |(i, a): (usize, &AgentCfg)| {
            Some(i) != index && a.name.to_lowercase() == name.to_lowercase()
        };
        if cfg.agent.iter().enumerate().any(taken) {
            return Err(format!("There is already an agent named {name}."));
        }
        let watch: Vec<String> = self
            .watch
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect();
        if let Some(bad) = watch
            .iter()
            .find(|path| !path.starts_with('/') && !path.starts_with("~/"))
        {
            return Err(format!("Start this path with / or ~/: {bad}"));
        }
        let process = self.process.trim();
        if process.contains('/') {
            return Err("Enter only the command name, without its folder.".into());
        }
        if watch.is_empty() && process.is_empty() {
            return Err("Enter a file, a folder or a process name.".into());
        }
        let enabled = index
            .and_then(|i| cfg.agent.get(i))
            .is_none_or(|a| a.enabled);
        Ok(AgentCfg {
            name: name.into(),
            watch,
            process: Some(process.to_string()).filter(|p| !p.is_empty()),
            enabled,
        })
    }
}

struct Shared {
    target: Retained<Target>,
    lines: RefCell<Vec<Line>>,
    /// True while the code moves the selection, which is not a pick by the user.
    quiet: Cell<bool>,
    dirty: Cell<bool>,
}

define_class!(
    /// Feeds the list, and reports typing, picks and closing.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "HeartbiiAgents"]
    #[ivars = Shared]
    struct Keeper;

    unsafe impl NSObjectProtocol for Keeper {}

    unsafe impl NSTableViewDataSource for Keeper {
        #[unsafe(method(numberOfRowsInTableView:))]
        fn count(&self, _: &NSTableView) -> isize {
            self.ivars().lines.borrow().len() as isize
        }
    }

    unsafe impl NSControlTextEditingDelegate for Keeper {
        #[unsafe(method(controlTextDidChange:))]
        fn typed(&self, note: &NSNotification) {
            let search = note
                .object()
                .is_some_and(|o| o.downcast_ref::<NSSearchField>().is_some());
            self.send(if search { List::Search } else { List::Typed });
        }
    }

    unsafe impl NSTableViewDelegate for Keeper {
        #[unsafe(method_id(tableView:viewForTableColumn:row:))]
        fn cell(
            &self,
            _: &NSTableView,
            column: Option<&NSTableColumn>,
            row: isize,
        ) -> Option<Retained<NSView>> {
            let lines = self.ivars().lines.borrow();
            let width = column.map_or(LIST, |c| c.width());
            lines
                .get(row as usize)
                .map(|line| cell(line, width, &self.ivars().target, self.mtm()))
        }

        #[unsafe(method_id(tableView:rowViewForRow:))]
        fn row(&self, _: &NSTableView, _: isize) -> Option<Retained<NSTableRowView>> {
            let row: Retained<GrayRow> = unsafe { msg_send![GrayRow::alloc(self.mtm()), init] };
            Some(row.into_super())
        }

        #[unsafe(method(tableView:shouldSelectRow:))]
        fn may_pick(&self, _: &NSTableView, row: isize) -> bool {
            self.ivars()
                .lines
                .borrow()
                .get(row as usize)
                .is_some_and(|line| line.index().is_some())
        }

        #[unsafe(method(tableViewSelectionDidChange:))]
        fn picked(&self, note: &NSNotification) {
            if self.ivars().quiet.get() {
                return;
            }
            let row = note
                .object()
                .and_then(|o| o.downcast::<NSTableView>().ok())
                .map_or(-1, |t| t.selectedRow());
            if let Some(index) = self
                .ivars()
                .lines
                .borrow()
                .get(row as usize)
                .and_then(Line::index)
            {
                self.send(List::Pick(index));
            }
        }
    }

    unsafe impl NSTextFieldDelegate for Keeper {}
    unsafe impl NSSearchFieldDelegate for Keeper {}

    unsafe impl NSTextDelegate for Keeper {
        #[unsafe(method(textDidChange:))]
        fn paths_typed(&self, _: &NSNotification) {
            self.send(List::Typed);
        }
    }

    unsafe impl NSTextViewDelegate for Keeper {
        /// Tab moves to the next field, as in the other fields of the form.
        #[unsafe(method(textView:doCommandBySelector:))]
        fn command(&self, view: &NSTextView, command: Sel) -> bool {
            move_focus(view, command)
        }
    }

    unsafe impl NSWindowDelegate for Keeper {
        #[unsafe(method(windowShouldClose:))]
        fn may_close(&self, _: &NSWindow) -> bool {
            if self.ivars().dirty.get() {
                self.send(List::AskClose);
            }
            !self.ivars().dirty.get()
        }

        #[unsafe(method(windowWillClose:))]
        fn closed(&self, _: &NSNotification) {
            self.send(List::Closed);
        }
    }
);

/// Moves to the next or previous field when `command` is a Tab key.
fn move_focus(view: &NSTextView, command: Sel) -> bool {
    let Some(window) = view.window() else {
        return false;
    };
    if command == sel!(insertTab:) {
        window.selectNextKeyView(None);
    } else if command == sel!(insertBacktab:) {
        window.selectPreviousKeyView(None);
    } else {
        return false;
    }
    true
}

impl Keeper {
    fn send(&self, msg: List) {
        self.ivars().target.send(Msg::List(msg));
    }
}

define_class!(
    /// Keeps the selection gray, so the text on it stays readable in every accent color.
    #[unsafe(super(NSTableRowView))]
    #[thread_kind = MainThreadOnly]
    #[name = "HeartbiiGrayRow"]
    struct GrayRow;

    impl GrayRow {
        #[unsafe(method_id(init))]
        fn init(this: Allocated<Self>) -> Retained<Self> {
            let this = this.set_ivars(());
            unsafe { msg_send![super(this), init] }
        }

        #[unsafe(method(isEmphasized))]
        fn is_emphasized(&self) -> bool {
            false
        }
    }
);

fn cell(line: &Line, width: f64, target: &Target, mtm: MainThreadMarker) -> Retained<NSView> {
    let page = Page::new(width, ROW, target, mtm);
    match line {
        Line::Group(title) => {
            let label = page.title(title, 2.0, 4.0, width - 4.0, ROW - 4.0, 12.0);
            label.setTextColor(Some(&NSColor::secondaryLabelColor()));
        }
        Line::Agent {
            index,
            name,
            state,
            busy,
            on,
        } => {
            page.dot(4.0, 0.0, ROW).setFillColor(&dot_color(*busy));
            page.text(name, 20.0, 0.0, 130.0, ROW, 13.0);
            page.note(state, 150.0, 0.0, width - 200.0, ROW, true);
            page.switch(name, *on, AGENT + *index as isize, width - 4.0, 0.0, ROW);
        }
    }
    page.view
}

#[derive(Debug, Clone, PartialEq)]
enum At {
    Agent(usize),
    New,
}

/// What waits for an answer in a sheet.
enum Next {
    Go(At, Form),
    Close,
    Delete,
}

pub struct Agents {
    window: Retained<NSWindow>,
    keeper: Retained<Keeper>,
    search: Retained<NSSearchField>,
    filter: Retained<NSSegmentedControl>,
    table: Retained<NSTableView>,
    none: Retained<NSTextField>,
    add: Retained<NSButton>,
    title: Retained<NSTextField>,
    state: Retained<NSTextField>,
    name: Retained<NSTextField>,
    watch: Retained<NSTextView>,
    process: Retained<NSTextField>,
    problem: Retained<NSTextField>,
    remove: Retained<NSButton>,
    cancel: Retained<NSButton>,
    save: Retained<NSButton>,
    /// `None` until the first update picks an agent.
    at: Option<At>,
    /// The form as it was when it was filled.
    base: Form,
    wait: Option<Next>,
}

impl Agents {
    pub fn open(target: &Retained<Target>, mtm: MainThreadMarker) -> Agents {
        let shared = Shared {
            target: target.clone(),
            lines: Default::default(),
            quiet: false.into(),
            dirty: false.into(),
        };
        let keeper: Retained<Keeper> =
            unsafe { msg_send![super(Keeper::alloc(mtm).set_ivars(shared)), init] };
        let page = Page::new(W, H, target, mtm);

        let search = NSSearchField::new(mtm);
        search.setPlaceholderString(Some(ns_string!("Search name or process")));
        search.setSendsSearchStringImmediately(true);
        page.wire(&search, SEARCH, "Search agents");
        unsafe { search.setDelegate(Some(ProtocolObject::from_ref(&*keeper))) };
        page.put(&search, 14.0, 12.0, LIST - 74.0, 28.0);
        page.button("Add", NEW, rect(LIST - 54.0, 12.0, 54.0, 28.0), false);
        let names = FILTERS.map(|(_, name)| name);
        let filter = page.segments(
            &names,
            0,
            FILTER,
            "Show",
            rect(14.0, 48.0, LIST - 14.0, 26.0),
        );

        let table = NSTableView::new(mtm);
        let column =
            NSTableColumn::initWithIdentifier(NSTableColumn::alloc(mtm), ns_string!("agent"));
        column.setWidth(LIST - 32.0);
        table.addTableColumn(&column);
        table.setHeaderView(None);
        table.setRowHeight(ROW);
        table.setIntercellSpacing(NSSize::new(0.0, 0.0));
        table.setStyle(NSTableViewStyle::Inset);
        table.setBackgroundColor(&NSColor::clearColor());
        unsafe {
            table.setDataSource(Some(ProtocolObject::from_ref(&*keeper)));
            table.setDelegate(Some(ProtocolObject::from_ref(&*keeper)));
            let _: () = msg_send![&*table, setAccessibilityLabel: ns_string!("Agents")];
        }
        let scroll = NSScrollView::new(mtm);
        scroll.setDrawsBackground(false);
        scroll.setHasVerticalScroller(true);
        scroll.setDocumentView(Some(&table));
        scroll.setFrame(rect(4.0, 82.0, LIST + 6.0, H - 82.0));
        scroll.setAutoresizingMask(NSAutoresizingMaskOptions::ViewHeightSizable);
        page.view.addSubview(&scroll);
        let none = page.note("No agent matches.", 14.0, 100.0, LIST - 14.0, 18.0, false);
        let add = page.button("Add", NEW, rect(14.0, 126.0, LIST - 14.0, 28.0), false);
        let divider = page.fill(
            rect(LIST + 14.0, 0.0, 1.0, H),
            0.0,
            &NSColor::separatorColor(),
        );
        divider.setAutoresizingMask(NSAutoresizingMaskOptions::ViewHeightSizable);

        let x = LIST + 36.0;
        let w = W - x - 20.0;
        let title = page.title("", x, 14.0, w, 26.0, 18.0);
        let state = page.note("", x, 42.0, w, 18.0, false);
        let field = |label: &str, y: f64| {
            page.text(label, x, y, w, 18.0, 12.0);
            let field = NSTextField::textFieldWithString(ns_string!(""), mtm);
            field.setFont(Some(&font(13.0, false)));
            unsafe {
                field.setDelegate(Some(ProtocolObject::from_ref(&*keeper)));
                let _: () = msg_send![&*field, setAccessibilityLabel: &*NSString::from_str(label)];
            }
            page.put(&field, x, y + 20.0, w, 24.0);
            field
        };
        let name = field("Name", 78.0);
        page.text(
            "Files or folders to watch, one per line",
            x,
            138.0,
            w,
            18.0,
            12.0,
        );
        let paths = NSTextView::scrollableTextView(mtm);
        paths.setBorderType(NSBorderType::BezelBorder);
        paths.setFrame(rect(x, 160.0, w, 78.0));
        page.view.addSubview(&paths);
        let watch = paths
            .documentView()
            .and_then(|v| v.downcast::<NSTextView>().ok())
            .expect("a text view");
        watch.setRichText(false);
        watch.setFont(Some(&font(12.0, false)));
        // These would change a path while it is typed.
        watch.setAutomaticQuoteSubstitutionEnabled(false);
        watch.setAutomaticDashSubstitutionEnabled(false);
        watch.setAutomaticTextReplacementEnabled(false);
        watch.setAutomaticSpellingCorrectionEnabled(false);
        watch.setAllowsUndo(true);
        watch.setDelegate(Some(ProtocolObject::from_ref(&*keeper)));
        unsafe {
            let _: () = msg_send![&*watch, setAccessibilityLabel: ns_string!("Files or folders to watch, one per line")];
        }
        page.button("Choose…", CHOOSE, rect(x, 244.0, 92.0, 28.0), false);
        let process = field("Process name", 288.0);
        page.note(
            "Counts its CPU use when the files stay quiet.",
            x,
            334.0,
            w,
            18.0,
            false,
        );
        let problem = page.note("", x, 366.0, w, 36.0, false);
        problem.setTextColor(Some(&NSColor::systemOrangeColor()));
        problem.setMaximumNumberOfLines(2);
        problem.setLineBreakMode(NSLineBreakMode::ByWordWrapping);
        problem.setFrame(problem.frameForAlignmentRect(rect(x, 366.0, w, 36.0)));

        let remove = page.button(
            "Reset to Built-in",
            REMOVE,
            rect(x, H - 44.0, 136.0, 28.0),
            false,
        );
        let cancel = page.button(
            "Cancel",
            CANCEL,
            rect(W - 184.0, H - 44.0, 78.0, 28.0),
            false,
        );
        let save = page.button("Save", SAVE, rect(W - 98.0, H - 44.0, 78.0, 28.0), false);
        save.setKeyEquivalent(ns_string!("\r"));
        for button in [&remove, &cancel, &save] {
            button.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
        }

        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::Resizable;
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                rect(0.0, 0.0, W, H),
                style,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { window.setReleasedWhenClosed(false) };
        // AppKit keeps the animation object of each opened window, and its memory.
        window.setAnimationBehavior(NSWindowAnimationBehavior::None);
        window.setTitle(ns_string!("Agents"));
        window.setContentView(Some(&page.view));
        // Only the list gains from more room, so the window grows in height alone.
        window.setContentMinSize(NSSize::new(W, 480.0));
        window.setContentMaxSize(NSSize::new(W, 2000.0));
        window.setDelegate(Some(ProtocolObject::from_ref(&*keeper)));
        window.center();

        let agents = Agents {
            window,
            keeper,
            search,
            filter,
            table,
            none,
            add,
            title,
            state,
            name,
            watch,
            process,
            problem,
            remove,
            cancel,
            save,
            at: None,
            base: Form::default(),
            wait: None,
        };
        agents.focus(mtm);
        agents.find();
        agents
    }

    #[cfg(debug_assertions)]
    pub fn shot(&self, path: &str) {
        if let Some(view) = self.window.contentView() {
            shot(&view, path);
        }
    }

    /// Brings the window to the front.
    pub fn focus(&self, mtm: MainThreadMarker) {
        #[allow(deprecated)]
        NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
        self.window.makeKeyAndOrderFront(None);
    }

    pub fn find(&self) {
        self.window.makeFirstResponder(Some(&self.search));
    }

    pub fn update(&mut self, cfg: &Config, snap: Option<&Snapshot>, error: Option<&str>) {
        let here: Vec<bool> = cfg.agent.iter().map(crate::probe::on_this_mac).collect();
        let query = self.search.stringValue().to_string();
        let filter = FILTERS[self.filter.selectedSegment().clamp(0, 2) as usize].0;
        let new = lines(cfg, snap, &here, &query, filter);
        if self.at.is_none() {
            // The form always shows an agent, also while the search matches none.
            let first = new.iter().find_map(Line::index).unwrap_or(0);
            if let Some(index) = (first < cfg.agent.len()).then_some(first) {
                self.go(At::Agent(index), Form::of(&cfg.agent[index]));
            }
        }

        let old = self.keeper.ivars().lines.replace(new.clone());
        let named = |lines: &[Line]| {
            lines
                .iter()
                .map(|l| {
                    if let Line::Agent { name, index, .. } = l {
                        (name.clone(), Some(*index))
                    } else {
                        (String::new(), None)
                    }
                })
                .collect::<Vec<_>>()
        };
        if named(&old) != named(&new) {
            self.table.reloadData();
        } else {
            // In place: a reload would cut the animation of a switch.
            for (row, line) in new
                .iter()
                .enumerate()
                .filter(|(row, line)| old[*row] != **line)
            {
                self.refresh_row(row, line);
            }
        }
        self.select();

        self.none.setHidden(!new.is_empty());
        let wanted = query.trim();
        self.add.setHidden(!new.is_empty() || wanted.is_empty());
        self.add
            .setTitle(&NSString::from_str(&format!("Add “{wanted}”")));

        let built_in = config::built_in(&self.base.name).filter(|_| self.at != Some(At::New));
        let (title, state) = match self.at {
            Some(At::Agent(index)) => {
                let agent = &cfg.agent[index];
                let seen = snap.and_then(|s| s.agents.get(index));
                let state = if here[index] {
                    activity(agent.enabled, seen, cfg.idle_minutes).1
                } else {
                    "Not found on this Mac".into()
                };
                (agent.name.clone(), state)
            }
            _ => (
                "New agent".into(),
                "Tell heartbii how to see that it works".into(),
            ),
        };
        set_text(&self.title, &title);
        set_text(&self.state, &state);
        self.name.setEnabled(built_in.is_none());
        let form = self.form();
        let index = self.index();
        let dirty = form != self.base;
        self.keeper.ivars().dirty.set(dirty);
        self.window.setDocumentEdited(dirty);
        let wrong = form.check(cfg, index).err();
        self.save.setEnabled(dirty && wrong.is_none());
        self.cancel.setEnabled(dirty || index.is_none());
        let removable = match (&built_in, index) {
            (Some(b), Some(i)) => {
                b.watch != cfg.agent[i].watch || b.process != cfg.agent[i].process
            }
            (None, Some(_)) => true,
            _ => false,
        };
        self.remove.setTitle(if built_in.is_some() {
            ns_string!("Reset to Built-in")
        } else {
            ns_string!("Delete…")
        });
        self.remove.setHidden(index.is_none());
        self.remove.setEnabled(removable);
        let problem = wrong
            .filter(|_| dirty)
            .or(error.map(String::from))
            .unwrap_or_default();
        set_text(&self.problem, &problem);
        self.problem.setToolTip(Some(&NSString::from_str(&problem)));
    }

    pub fn handle(&mut self, msg: List, cfg: &mut Config) -> Outcome {
        match msg {
            List::Search | List::Typed | List::Closed => {}
            List::Pick(index) if self.at == Some(At::Agent(index)) => {}
            List::Pick(index) => {
                if let Some(agent) = cfg.agent.get(index) {
                    self.leave(Next::Go(At::Agent(index), Form::of(agent)));
                }
            }
            List::New => {
                // A search without a match becomes the name of the new agent.
                let empty = self.keeper.ivars().lines.borrow().is_empty();
                let name = if empty {
                    self.search.stringValue().to_string().trim().into()
                } else {
                    String::new()
                };
                self.leave(Next::Go(
                    At::New,
                    Form {
                        name,
                        ..Form::default()
                    },
                ));
            }
            List::Save => return self.store(cfg),
            List::Cancel => match self.at {
                Some(At::New) => self.at = None,
                _ => self.fill(self.base.clone()),
            },
            List::Remove => {
                let Some(index) = self.index() else {
                    return Outcome::Same;
                };
                if let Some(built_in) = config::built_in(&cfg.agent[index].name) {
                    let enabled = cfg.agent[index].enabled;
                    cfg.agent[index] = AgentCfg {
                        enabled,
                        ..built_in
                    };
                    self.go(At::Agent(index), Form::of(&cfg.agent[index]));
                    return Outcome::Changed { removed: None };
                }
                self.wait = Some(Next::Delete);
                self.ask(
                    &format!("Delete {}?", cfg.agent[index].name),
                    "heartbii will no longer look for it.",
                    &["Delete", "Cancel"],
                );
            }
            List::Choose => self.choose(),
            List::Chosen(paths) => {
                let mut form = self.form();
                for path in paths
                    .iter()
                    .filter(|path| !form.watch.lines().any(|l| l == path.as_str()))
                    .cloned()
                    .collect::<Vec<_>>()
                {
                    if !form.watch.is_empty() && !form.watch.ends_with('\n') {
                        form.watch.push('\n');
                    }
                    form.watch.push_str(&path);
                }
                self.fill(form);
            }
            List::AskClose => self.leave(Next::Close),
            List::Answer(button) => match (self.wait.take(), button) {
                (Some(Next::Delete), 0) => {
                    let Some(index) = self.index() else {
                        return Outcome::Same;
                    };
                    cfg.agent.remove(index);
                    self.at = None;
                    return Outcome::Changed {
                        removed: Some(index),
                    };
                }
                (Some(Next::Delete), _) | (None, _) => {}
                (Some(next), 0) => {
                    let outcome = self.store(cfg);
                    if matches!(outcome, Outcome::Changed { .. }) {
                        self.follow(next);
                    }
                    return outcome;
                }
                (Some(next), 1) => {
                    self.fill(self.base.clone());
                    self.follow(next);
                }
                _ => {}
            },
        }
        Outcome::Same
    }

    fn index(&self) -> Option<usize> {
        match self.at {
            Some(At::Agent(index)) => Some(index),
            _ => None,
        }
    }

    fn form(&self) -> Form {
        Form {
            name: self.name.stringValue().to_string(),
            watch: self.watch.string().to_string(),
            process: self.process.stringValue().to_string(),
        }
    }

    fn fill(&self, form: Form) {
        set_text(&self.name, &form.name);
        self.watch.setString(&NSString::from_str(&form.watch));
        set_text(&self.process, &form.process);
    }

    fn go(&mut self, at: At, form: Form) {
        // A new agent is unsaved work from the start, also when only its name is filled in.
        self.base = if at == At::New {
            Form::default()
        } else {
            form.clone()
        };
        let first = (at == At::New).then_some(&self.name);
        self.fill(form);
        if let Some(field) = first {
            field.setEnabled(true);
            self.window.makeFirstResponder(Some(field));
        }
        self.at = Some(at);
    }

    fn follow(&mut self, next: Next) {
        match next {
            Next::Go(at, form) => self.go(at, form),
            Next::Close => {
                self.keeper.ivars().dirty.set(false);
                self.window.close();
            }
            Next::Delete => {}
        }
    }

    /// Does `next`, but first asks what to do with unsaved changes.
    fn leave(&mut self, next: Next) {
        if self.form() == self.base {
            return self.follow(next);
        }
        let name = if self.base.name.is_empty() {
            "the new agent".into()
        } else {
            self.base.name.clone()
        };
        self.wait = Some(next);
        self.ask(
            &format!("Save changes to {name}?"),
            "Your changes are lost if you do not save them.",
            &["Save", "Don’t Save", "Cancel"],
        );
    }

    fn store(&mut self, cfg: &mut Config) -> Outcome {
        let index = self.index();
        let Ok(agent) = self.form().check(cfg, index) else {
            return Outcome::Same;
        };
        let form = Form::of(&agent);
        let index = match index {
            Some(index) => {
                cfg.agent[index] = agent;
                index
            }
            None => {
                cfg.agent.push(agent);
                // The new agent must be in sight.
                set_text(&self.search, "");
                self.filter.setSelectedSegment(0);
                cfg.agent.len() - 1
            }
        };
        self.go(At::Agent(index), form);
        Outcome::Changed { removed: None }
    }

    fn refresh_row(&self, row: usize, line: &Line) {
        let Line::Agent {
            state, busy, on, ..
        } = line
        else {
            return;
        };
        let Some(view) = self
            .table
            .viewAtColumn_row_makeIfNecessary(0, row as isize, false)
        else {
            return;
        };
        // In the order that `cell` adds them.
        let parts = view.subviews();
        if let Some(dot) = parts.objectAtIndex(0).downcast_ref::<NSBox>() {
            dot.setFillColor(&dot_color(*busy));
        }
        if let Some(label) = parts.objectAtIndex(2).downcast_ref::<NSTextField>() {
            set_text(label, state);
        }
        if let Some(switch) = parts.objectAtIndex(3).downcast_ref::<NSSwitch>() {
            set_on(switch, *on);
        }
    }

    /// Selects the row of the agent in the form.
    fn select(&self) {
        let index = self.index();
        let row = self
            .keeper
            .ivars()
            .lines
            .borrow()
            .iter()
            .position(|line| index.is_some() && line.index() == index);
        if self.table.selectedRow() == row.map_or(-1, |r| r as isize) {
            return;
        }
        self.keeper.ivars().quiet.set(true);
        match row {
            Some(row) => {
                self.table.selectRowIndexes_byExtendingSelection(
                    &NSIndexSet::indexSetWithIndex(row),
                    false,
                );
                self.table.scrollRowToVisible(row as isize);
            }
            None => unsafe { self.table.deselectAll(None) },
        }
        self.keeper.ivars().quiet.set(false);
    }

    /// Asks in a sheet, so the rest of the app keeps running.
    fn ask(&self, title: &str, text: &str, buttons: &[&str]) {
        let alert = NSAlert::new(self.keeper.mtm());
        alert.setMessageText(&NSString::from_str(title));
        alert.setInformativeText(&NSString::from_str(text));
        for button in buttons {
            alert.addButtonWithTitle(&NSString::from_str(button));
        }
        let keeper = self.keeper.clone();
        let answer = block2::RcBlock::new(move |code: NSModalResponse| {
            keeper.send(List::Answer(code - NSAlertFirstButtonReturn))
        });
        alert.beginSheetModalForWindow_completionHandler(&self.window, Some(&answer));
    }

    fn choose(&self) {
        let panel = NSOpenPanel::openPanel(self.keeper.mtm());
        panel.setCanChooseDirectories(true);
        panel.setCanChooseFiles(true);
        panel.setAllowsMultipleSelection(true);
        // Agents keep their sessions in folders that start with a dot.
        panel.setShowsHiddenFiles(true);
        let home = std::env::var("HOME").unwrap_or_default();
        panel.setDirectoryURL(Some(&NSURL::fileURLWithPath(&NSString::from_str(&home))));
        let (keeper, open) = (self.keeper.clone(), panel.clone());
        let done = block2::RcBlock::new(move |code: NSModalResponse| {
            if code == NSModalResponseOK {
                let urls = open.URLs();
                let paths = urls
                    .iter()
                    .filter_map(|url| url.path())
                    .map(|path| short(&path.to_string(), &home))
                    .collect();
                keeper.send(List::Chosen(paths));
            }
        });
        panel.beginSheetModalForWindow_completionHandler(&self.window, &done);
    }
}

/// `path` with "~/" in place of the home folder.
fn short(path: &str, home: &str) -> String {
    match path
        .strip_prefix(home)
        .and_then(|rest| rest.strip_prefix('/'))
    {
        Some(rest) if !home.is_empty() => format!("~/{rest}"),
        _ => path.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::AgentState;

    fn names(lines: &[Line]) -> Vec<&str> {
        lines
            .iter()
            .map(|line| match line {
                Line::Group(title) => title,
                Line::Agent { name, .. } => name.as_str(),
            })
            .collect()
    }

    fn sample() -> (Config, Snapshot, Vec<bool>) {
        let mut cfg = config::defaults();
        cfg.agent.retain(|a| {
            ["opencode", "pi", "agy", "Cursor CLI", "Hermes"].contains(&a.name.as_str())
        });
        let idle = |a: &AgentCfg| (a.name == "pi").then_some(3);
        let state = |a| AgentState {
            idle_secs: idle(a),
            ..Default::default()
        };
        let snap = Snapshot {
            agents: cfg.agent.iter().map(state).collect(),
            ..Default::default()
        };
        let here = cfg.agent.iter().map(|a| a.name != "Cursor CLI").collect();
        (cfg, snap, here)
    }

    #[test]
    fn working_agents_come_first_then_names_in_two_groups() {
        let (cfg, snap, here) = sample();
        let all = lines(&cfg, Some(&snap), &here, "", Filter::All);
        assert_eq!(
            names(&all),
            [
                "On this Mac",
                "pi",
                "agy",
                "Hermes",
                "opencode",
                "Not found",
                "Cursor CLI"
            ]
        );
        let here_only = lines(&cfg, Some(&snap), &here, "", Filter::Here);
        assert_eq!(
            names(&here_only),
            ["On this Mac", "pi", "agy", "Hermes", "opencode"]
        );
        let on = lines(&cfg, Some(&snap), &here, "", Filter::On);
        assert_eq!(
            names(&on),
            [
                "On this Mac",
                "pi",
                "agy",
                "opencode",
                "Not found",
                "Cursor CLI"
            ]
        );
    }

    #[test]
    fn search_looks_at_name_and_process_and_ignores_case() {
        let (cfg, snap, here) = sample();
        let find = |query| lines(&cfg, Some(&snap), &here, query, Filter::All);
        assert_eq!(names(&find(" CURSOR-agent ")), ["Not found", "Cursor CLI"]);
        assert_eq!(names(&find("HERM")), ["On this Mac", "Hermes"]);
        assert!(find("zzz").is_empty());
    }

    #[test]
    fn form_reads_back_and_reports_mistakes() {
        let cfg = config::defaults();
        assert_eq!(
            Form::of(&cfg.agent[0]).check(&cfg, Some(0)),
            Ok(cfg.agent[0].clone())
        );
        let form = |name: &str, watch: &str, process: &str| {
            Form {
                name: name.into(),
                watch: watch.into(),
                process: process.into(),
            }
            .check(&cfg, None)
        };
        let mine = form(" mine ", " ~/a b \n\n/c", "").unwrap();
        assert_eq!(
            (mine.name.as_str(), mine.process, mine.enabled),
            ("mine", None, true)
        );
        assert_eq!(mine.watch, ["~/a b", "/c"]);
        for (name, watch, process) in [
            (" ", "~/a", ""),
            ("PI", "~/a", ""),
            ("x", "a/b", ""),
            ("x", "", "/bin/x"),
            ("x", "", " "),
        ] {
            assert!(
                form(name, watch, process).is_err(),
                "{name} {watch} {process}"
            );
        }
    }

    #[test]
    fn chosen_paths_use_the_short_home() {
        assert_eq!(short("/Users/me/.x/y", "/Users/me"), "~/.x/y");
        assert_eq!(short("/Users/meta/x", "/Users/me"), "/Users/meta/x");
        assert_eq!(short("/opt/x", ""), "/opt/x");
    }
}
