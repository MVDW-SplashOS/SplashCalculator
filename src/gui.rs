//! The window: a mode menu in the header bar, the history, the expression
//! with a live preview, and the keys of the current mode.

use crate::eval::{self, Angle, Context};
use crate::number::{Format, Num};
use crate::ui::{self, Settings};
use crate::units::{self, CATEGORIES};
use crate::APP_ID;
use adw::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Basic,
    Advanced,
    Programming,
    Conversion,
}

const MODES: [(Mode, &str, &str); 4] = [
    (Mode::Basic, "basic", "Basic"),
    (Mode::Advanced, "advanced", "Advanced"),
    (Mode::Programming, "programming", "Programming"),
    (Mode::Conversion, "conversion", "Conversion"),
];
const FORMATS: [(Format, &str, &str); 4] = [
    (Format::Automatic, "automatic", "Automatic"),
    (Format::Fixed, "fixed", "Fixed"),
    (Format::Scientific, "scientific", "Scientific"),
    (Format::Engineering, "engineering", "Engineering"),
];
const BASES: [(u32, &str); 4] = [(10, "Decimal"), (16, "Hexadecimal"), (8, "Octal"), (2, "Binary")];
const WORDS: [u32; 4] = [64, 32, 16, 8];

/// What a key does.
#[derive(Clone, Copy)]
enum Key {
    /// type this text
    Ins(&'static str),
    /// type it, then go back this many characters: |▯|
    Around(&'static str, i32),
    Clear,
    Back,
    Solve,
}
use Key::*;

/// label, tooltip, style class, what it does
type KeyDef = (&'static str, &'static str, &'static str, Key);

const BASIC: &[&[KeyDef]] = &[
    &[("C", "Clear [Esc]", "operator", Clear), ("(", "Open Bracket", "operator", Ins("(")), (")", "Close Bracket", "operator", Ins(")")), ("mod", "Remainder", "operator", Ins(" mod ")), ("⌫", "Backspace", "operator", Back)],
    &[("7", "", "", Ins("7")), ("8", "", "", Ins("8")), ("9", "", "", Ins("9")), ("÷", "Divide [/]", "operator", Ins("÷")), ("√", "Square Root [Ctrl+R]", "operator", Ins("√"))],
    &[("4", "", "", Ins("4")), ("5", "", "", Ins("5")), ("6", "", "", Ins("6")), ("×", "Multiply [*]", "operator", Ins("×")), ("x²", "Square", "operator", Ins("²"))],
    &[("1", "", "", Ins("1")), ("2", "", "", Ins("2")), ("3", "", "", Ins("3")), ("−", "Subtract [-]", "operator", Ins("−")), ("%", "Percentage", "operator", Ins("%"))],
    &[("0", "", "", Ins("0")), (".", "Decimal Point", "", Ins(".")), ("π", "Pi [Ctrl+P]", "", Ins("π")), ("+", "Add", "operator", Ins("+")), ("=", "Calculate Result [Enter]", "suggested-action", Solve)],
];

const ADVANCED: &[&[KeyDef]] = &[
    &[("sin", "Sine", "", Ins("sin ")), ("cos", "Cosine", "", Ins("cos ")), ("tan", "Tangent", "", Ins("tan ")), ("xʸ", "Power [^]", "", Ins("^")), ("x⁻¹", "Inverse", "", Ins("⁻¹")), ("n!", "Factorial", "", Ins("!"))],
    &[("sin⁻¹", "Arc Sine", "", Ins("sin⁻¹ ")), ("cos⁻¹", "Arc Cosine", "", Ins("cos⁻¹ ")), ("tan⁻¹", "Arc Tangent", "", Ins("tan⁻¹ ")), ("ln", "Natural Logarithm", "", Ins("ln ")), ("log", "Logarithm, Base 10", "", Ins("log ")), ("log₂", "Logarithm, Base 2", "", Ins("log2 "))],
    &[("sinh", "Hyperbolic Sine", "", Ins("sinh ")), ("cosh", "Hyperbolic Cosine", "", Ins("cosh ")), ("tanh", "Hyperbolic Tangent", "", Ins("tanh ")), ("∛", "Cube Root", "", Ins("∛")), ("|x|", "Absolute Value", "", Around("||", 1)), ("e", "Euler’s Number", "", Ins("e"))],
];

const PROGRAMMING: &[&[KeyDef]] = &[
    &[("A", "", "", Ins("A")), ("B", "", "", Ins("B")), ("C", "", "", Ins("C")), ("D", "", "", Ins("D")), ("E", "", "", Ins("E")), ("F", "", "", Ins("F"))],
    &[("AND", "Bitwise AND", "operator", Ins(" and ")), ("OR", "Bitwise OR", "operator", Ins(" or ")), ("XOR", "Bitwise XOR", "operator", Ins(" xor ")), ("NOT", "Bitwise NOT", "operator", Ins("not ")), ("≪", "Shift Left", "operator", Ins("≪")), ("≫", "Shift Right", "operator", Ins("≫"))],
];

pub fn startup(app: &adw::Application) {
    ui::style(include_str!("style.css"));
    ui::about!(app, APP_ID, "Calculator");
    let a = app.clone();
    ui::action(app, app, "app", "new-window", &["<Control>n"], move || Window::new(&a).window.present());
    let a = app.clone();
    ui::action(app, app, "app", "quit", &["<Control>q"], move || a.quit());
    app.set_accels_for_action("window.close", &["<Control>w"]);
    for (i, (_, id, _)) in MODES.iter().enumerate() {
        app.set_accels_for_action(&format!("win.mode::{id}"), &[&format!("<Alt>{}", i + 1)]);
    }
}

pub struct Window {
    pub window: adw::ApplicationWindow,
    pub entry: gtk::Entry,
    pub preview: gtk::Label,
    pub history: gtk::ListBox,
    pub converter: Converter,
    history_view: gtk::ScrolledWindow,
    mode_button: gtk::MenuButton,
    pages: gtk::Stack,
    advanced: gtk::Box,
    programming: gtk::Box,
    /// the hexadecimal, decimal, octal and binary readouts
    readouts: Vec<(u32, gtk::Label)>,
    bits: Vec<gtk::Button>,
    /// keys that are digits in some bases only
    digits: RefCell<Vec<(u32, gtk::Button)>>,
    ctx: RefCell<Context>,
    mode: Cell<Mode>,
    format: Cell<Format>,
    base: Cell<u32>,
    /// the entry still shows this result: a digit starts over, an operator
    /// goes on with it (at full precision, through `ans`)
    shown: RefCell<Option<String>>,
    settings: Settings,
}

impl Window {
    pub fn new(app: &adw::Application) -> Rc<Window> {
        let settings = Settings::open("splash-calculator");

        let entry = gtk::Entry::builder().hexpand(true).xalign(1.0).has_frame(false).input_purpose(gtk::InputPurpose::FreeForm).build();
        entry.add_css_class("calc-entry");
        entry.update_property(&[gtk::accessible::Property::Label("Expression")]);
        let preview = gtk::Label::builder().xalign(1.0).selectable(false).ellipsize(gtk::pango::EllipsizeMode::End).label(" ").build();
        preview.add_css_class("calc-preview");
        let history = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).valign(gtk::Align::End).build();
        history.add_css_class("calc-history");
        let history_view = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).min_content_height(70).child(&history).build();

        let advanced = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let programming = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let keys = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).margin_start(12).margin_end(12).margin_bottom(12).build();
        keys.append(&advanced);
        keys.append(&programming);

        let calc = gtk::Box::new(gtk::Orientation::Vertical, 0);
        calc.append(&history_view);
        calc.append(&entry);
        calc.append(&preview);
        calc.append(&keys);

        let converter = Converter::new(&settings);
        let pages = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).hhomogeneous(false).vhomogeneous(false).build();
        pages.add_named(&calc, Some("calc"));
        pages.add_named(&converter.page, Some("conversion"));

        let modes = gio::Menu::new();
        for (_, id, name) in MODES {
            modes.append(Some(name), Some(&format!("win.mode::{id}")));
        }
        let mode_button = gtk::MenuButton::builder().menu_model(&modes).always_show_arrow(true).tooltip_text("Mode").focus_on_click(false).build();
        let menu = gio::Menu::new();
        let top = gio::Menu::new();
        top.append(Some("_New Window"), Some("app.new-window"));
        top.append(Some("_Clear History"), Some("win.clear-history"));
        menu.append_section(None, &top);
        let formats = gio::Menu::new();
        for (_, id, name) in FORMATS {
            formats.append(Some(name), Some(&format!("win.format::{id}")));
        }
        menu.append_section(Some("Result Format"), &formats);
        let bottom = gio::Menu::new();
        bottom.append(Some("_About Calculator"), Some("app.about"));
        menu.append_section(None, &bottom);
        let menu_button = gtk::MenuButton::builder().icon_name("open-menu-symbolic").menu_model(&menu).tooltip_text("Main Menu").primary(true).focus_on_click(false).build();

        let header = adw::HeaderBar::new();
        header.set_title_widget(Some(&mode_button));
        header.pack_end(&menu_button);
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.set_content(Some(&pages));
        let window = adw::ApplicationWindow::builder().application(app).title("Calculator").default_width(380).default_height(600).width_request(340).content(&view).build();

        let by_id = |id: Option<String>| MODES.iter().find(|m| Some(m.1) == id.as_deref()).map(|m| m.0);
        let mode = by_id(settings.string("mode")).unwrap_or(Mode::Basic);
        let format = FORMATS.iter().find(|f| Some(f.1) == settings.string("format").as_deref()).map(|f| f.0).unwrap_or_default();
        let angle = match settings.string("angle").as_deref() {
            Some("radians") => Angle::Radians,
            Some("gradians") => Angle::Gradians,
            _ => Angle::Degrees,
        };
        let bits = settings.int("word", 64) as u32;
        let base = settings.int("base", 10) as u32;

        // the readouts and the bit field of programming mode
        let readout_grid = gtk::Grid::builder().column_spacing(10).row_spacing(2).margin_start(4).margin_end(4).build();
        let mut readouts = Vec::new();
        for (i, (b, name)) in [(16, "HEX"), (10, "DEC"), (8, "OCT"), (2, "BIN")].into_iter().enumerate() {
            let tag = gtk::Label::builder().label(name).xalign(0.0).build();
            tag.add_css_class("caption");
            tag.add_css_class("dim-label");
            let value = gtk::Label::builder().xalign(1.0).hexpand(true).selectable(true).can_focus(false).ellipsize(gtk::pango::EllipsizeMode::Start).build();
            value.add_css_class("monospace");
            value.add_css_class("caption");
            readout_grid.attach(&tag, 0, i as i32, 1, 1);
            readout_grid.attach(&value, 1, i as i32, 1, 1);
            readouts.push((b, value));
        }
        let bit_grid = gtk::Grid::builder().column_homogeneous(true).build();
        bit_grid.add_css_class("calc-bits");
        let bit_keys: Vec<gtk::Button> = (0..64)
            .map(|i| {
                let b = gtk::Button::builder().label("0").focus_on_click(false).can_focus(false).tooltip_text(format!("Bit {i}")).build();
                b.add_css_class("flat");
                // 32 per row, a gap every 8
                let col = 31 - i % 32;
                b.set_margin_start(if col % 8 == 0 && col > 0 { 4 } else { 0 });
                bit_grid.attach(&b, col, (1 - i / 32) * 2, 1, 1);
                b
            })
            .collect();

        let w = Rc::new(Window {
            window,
            entry,
            preview,
            history,
            converter,
            history_view,
            mode_button,
            pages,
            advanced,
            programming,
            readouts,
            bits: bit_keys,
            digits: RefCell::default(),
            ctx: RefCell::new(Context { angle, ..Context::default() }),
            mode: Cell::new(mode),
            format: Cell::new(format),
            base: Cell::new(if BASES.iter().any(|b| b.0 == base) { base } else { 10 }),
            shown: RefCell::default(),
            settings,
        });
        w.ctx.borrow_mut().bits = if WORDS.contains(&bits) { bits } else { 64 };

        keys.append(&w.key_grid(BASIC, false));
        w.build_advanced(angle);
        w.build_programming(&readout_grid, &bit_grid);
        w.actions(app, mode, format);
        w.connect_entry();
        for (i, b) in w.bits.iter().enumerate() {
            let this = Rc::downgrade(&w);
            b.connect_clicked(move |_| {
                if let Some(w) = this.upgrade() {
                    w.toggle_bit(i as u32);
                }
            });
        }
        w.apply_mode();

        // the callbacks hold weak references: the window keeps the state
        let keep = RefCell::new(Some(w.clone()));
        w.window.connect_destroy(move |_| drop(keep.take()));
        w
    }

    // ---- building -----------------------------------------------------

    fn key_grid(self: &Rc<Self>, rows: &[&[KeyDef]], dense: bool) -> gtk::Grid {
        let gap = if dense { 4 } else { 6 };
        let grid = gtk::Grid::builder().row_spacing(gap).column_spacing(gap).column_homogeneous(true).row_homogeneous(true).build();
        grid.add_css_class("calc-keys");
        if dense {
            grid.add_css_class("dense");
        }
        for (y, row) in rows.iter().enumerate() {
            for (x, (label, tip, class, key)) in row.iter().enumerate() {
                let b = gtk::Button::builder().label(*label).focus_on_click(false).build();
                if *label == "⌫" {
                    b.set_icon_name("edit-clear-symbolic");
                }
                if !tip.is_empty() {
                    b.set_tooltip_text(Some(tip));
                }
                if !class.is_empty() {
                    b.add_css_class(class);
                }
                if let Some(d) = Some(label).filter(|_| matches!(key, Ins(_))).and_then(|l| l.chars().next()?.to_digit(16)).filter(|_| label.len() == 1 && *label != "e") {
                    self.digits.borrow_mut().push((d, b.clone()));
                }
                let (this, key) = (Rc::downgrade(self), *key);
                b.connect_clicked(move |_| {
                    if let Some(w) = this.upgrade() {
                        w.press(key);
                    }
                });
                grid.attach(&b, x as i32, y as i32, 1, 1);
            }
        }
        grid
    }

    fn build_advanced(self: &Rc<Self>, angle: Angle) {
        let names = ["Degrees", "Radians", "Gradians"];
        let drop = gtk::DropDown::from_strings(&names);
        drop.set_tooltip_text(Some("Angle Unit"));
        drop.set_selected(match angle {
            Angle::Degrees => 0,
            Angle::Radians => 1,
            Angle::Gradians => 2,
        });
        drop.set_halign(gtk::Align::Start);
        let this = Rc::downgrade(self);
        drop.connect_selected_notify(move |d| {
            let Some(w) = this.upgrade() else { return };
            let i = d.selected() as usize;
            w.ctx.borrow_mut().angle = [Angle::Degrees, Angle::Radians, Angle::Gradians][i];
            w.settings.set_string("angle", &names[i].to_lowercase());
            w.refresh();
        });
        self.advanced.append(&drop);
        self.advanced.append(&self.key_grid(ADVANCED, true));
    }

    fn build_programming(self: &Rc<Self>, readouts: &gtk::Grid, bits: &gtk::Grid) {
        let names: Vec<&str> = BASES.iter().map(|b| b.1).collect();
        let base = gtk::DropDown::from_strings(&names);
        base.set_tooltip_text(Some("Number Base"));
        base.set_selected(BASES.iter().position(|b| b.0 == self.base.get()).unwrap_or(0) as u32);
        let this = Rc::downgrade(self);
        base.connect_selected_notify(move |d| {
            let Some(w) = this.upgrade() else { return };
            let b = BASES[d.selected() as usize].0;
            w.change_base(b);
            w.settings.set_int("base", b as i32);
        });
        let word = gtk::DropDown::from_strings(&["64-bit", "32-bit", "16-bit", "8-bit"]);
        word.set_tooltip_text(Some("Word Size"));
        word.set_selected(WORDS.iter().position(|b| *b == self.ctx.borrow().bits).unwrap_or(0) as u32);
        let this = Rc::downgrade(self);
        word.connect_selected_notify(move |d| {
            let Some(w) = this.upgrade() else { return };
            let b = WORDS[d.selected() as usize];
            w.ctx.borrow_mut().bits = b;
            w.settings.set_int("word", b as i32);
            w.refresh();
        });
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        row.append(&base);
        row.append(&word);
        self.programming.append(readouts);
        self.programming.append(bits);
        self.programming.append(&row);
        self.programming.append(&self.key_grid(PROGRAMMING, true));
    }

    fn actions(self: &Rc<Self>, app: &adw::Application, mode: Mode, format: Format) {
        let id = MODES.iter().find(|m| m.0 == mode).unwrap().1;
        let action = gio::SimpleAction::new_stateful("mode", Some(glib::VariantTy::STRING), &id.to_variant());
        let this = Rc::downgrade(self);
        action.connect_activate(move |a, v| {
            let (Some(w), Some(v)) = (this.upgrade(), v.and_then(|v| v.get::<String>())) else { return };
            if let Some(m) = MODES.iter().find(|m| m.1 == v) {
                a.set_state(&v.to_variant());
                w.set_mode(m.0);
            }
        });
        self.window.add_action(&action);

        let id = FORMATS.iter().find(|f| f.0 == format).unwrap().1;
        let action = gio::SimpleAction::new_stateful("format", Some(glib::VariantTy::STRING), &id.to_variant());
        let this = Rc::downgrade(self);
        action.connect_activate(move |a, v| {
            let (Some(w), Some(v)) = (this.upgrade(), v.and_then(|v| v.get::<String>())) else { return };
            if let Some(f) = FORMATS.iter().find(|f| f.1 == v) {
                a.set_state(&v.to_variant());
                w.format.set(f.0);
                w.settings.set_string("format", &v);
                w.refresh();
            }
        });
        self.window.add_action(&action);

        let this = Rc::downgrade(self);
        ui::action(app, &self.window, "win", "clear-history", &["<Control><Shift>Delete"], move || {
            if let Some(w) = this.upgrade() {
                w.history.remove_all();
            }
        });
        for (name, keys, text) in [("insert-pi", "<Control>p", "π"), ("insert-root", "<Control>r", "√")] {
            let this = Rc::downgrade(self);
            ui::action(app, &self.window, "win", name, &[keys], move || {
                if let Some(w) = this.upgrade() {
                    w.press(Ins(text));
                }
            });
        }
    }

    fn connect_entry(self: &Rc<Self>) {
        let this = Rc::downgrade(self);
        self.entry.connect_changed(move |_| {
            if let Some(w) = this.upgrade() {
                w.refresh();
            }
        });
        let this = Rc::downgrade(self);
        self.entry.connect_activate(move |_| {
            if let Some(w) = this.upgrade() {
                w.solve();
            }
        });
        // before the entry sees them: * / - become × ÷ −, and typing after
        // a result starts over or goes on
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let this = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, state| {
            let Some(w) = this.upgrade() else { return glib::Propagation::Proceed };
            if state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK) {
                return glib::Propagation::Proceed;
            }
            let text = match key {
                gdk::Key::Escape => {
                    w.press(Clear);
                    return glib::Propagation::Stop;
                }
                // GTK turns = into nothing special: let it solve, unless
                // this is the start of `x = 5`
                gdk::Key::equal if !is_name(&w.entry.text()) => {
                    w.solve();
                    return glib::Propagation::Stop;
                }
                gdk::Key::asterisk | gdk::Key::KP_Multiply => "×".to_string(),
                gdk::Key::slash | gdk::Key::KP_Divide => "÷".to_string(),
                gdk::Key::minus | gdk::Key::KP_Subtract => "−".to_string(),
                gdk::Key::KP_Separator | gdk::Key::KP_Decimal => ".".to_string(),
                _ => match key.to_unicode().filter(|c| !c.is_control()) {
                    Some(c) if w.shown.borrow().is_some() => c.to_string(),
                    _ => return glib::Propagation::Proceed,
                },
            };
            w.insert(&text);
            glib::Propagation::Stop
        });
        self.entry.add_controller(keys);
    }

    // ---- behaviour ----------------------------------------------------

    pub fn set_mode(&self, mode: Mode) {
        self.mode.set(mode);
        let id = MODES.iter().find(|m| m.0 == mode).unwrap().1;
        self.settings.set_string("mode", id);
        self.apply_mode();
    }

    fn apply_mode(&self) {
        let mode = self.mode.get();
        self.mode_button.set_label(MODES.iter().find(|m| m.0 == mode).unwrap().2);
        self.advanced.set_visible(mode == Mode::Advanced);
        self.programming.set_visible(mode == Mode::Programming);
        // a result shown in hexadecimal means something else in decimal
        if self.shown.take().is_some() {
            self.entry.set_text("");
        }
        self.ctx.borrow_mut().base = if mode == Mode::Programming { self.base.get() } else { 10 };
        self.update_digits();
        // each mode has its own natural size
        self.window.set_default_size(if mode == Mode::Programming { 560 } else { 380 }, 600);
        if mode == Mode::Conversion {
            self.pages.set_visible_child_name("conversion");
            self.converter.focus();
        } else {
            self.pages.set_visible_child_name("calc");
            self.entry.grab_focus_without_selecting();
        }
        self.refresh();
    }

    fn update_digits(&self) {
        let base = self.ctx.borrow().base;
        for (d, b) in self.digits.borrow().iter() {
            b.set_sensitive(*d < base);
        }
    }

    /// The entry's number moves to the new base with it.
    fn change_base(&self, base: u32) {
        let value = self.value();
        self.base.set(base);
        self.ctx.borrow_mut().base = base;
        self.update_digits();
        match value {
            Some(v) if v.is_integer() => self.put_result(&v),
            _ => self.refresh(),
        }
    }

    /// A button of the keypad.
    fn press(&self, key: Key) {
        match key {
            Ins(t) => self.insert(t),
            Around(t, back) => {
                self.insert(t);
                self.entry.set_position(self.entry.position() - back);
            }
            Clear => {
                self.shown.take();
                self.entry.set_text("");
                self.entry.grab_focus_without_selecting();
            }
            Back => {
                self.shown.take();
                if let Some((a, b)) = self.entry.selection_bounds() {
                    self.entry.delete_text(a, b);
                } else {
                    let p = self.entry.position();
                    if p > 0 {
                        self.entry.delete_text(p - 1, p);
                    }
                }
            }
            Solve => self.solve(),
        }
    }

    pub fn insert(&self, text: &str) {
        if self.shown.take().is_some() {
            // an operator goes on with the result
            let c = text.trim_start().chars().next().unwrap_or(' ');
            let goes_on = "+−×÷%^!²³⁻≪≫*/-|&".contains(c) || ["mod", "and", "or", "xor"].contains(&text.trim());
            if !goes_on {
                self.entry.set_text("");
            }
            self.entry.set_position(-1);
        }
        self.entry.delete_selection();
        let mut pos = self.entry.position();
        self.entry.insert_text(text, &mut pos);
        self.entry.set_position(pos);
        if !self.entry.has_focus() {
            self.entry.grab_focus_without_selecting();
            self.entry.set_position(pos);
        }
    }

    /// A result as this mode writes it.
    fn show(&self, v: &Num) -> String {
        let ctx = self.ctx.borrow();
        match eval::to_word(v, ctx.bits) {
            Some(word) if self.mode.get() == Mode::Programming && ctx.base != 10 => in_base(word, ctx.base),
            _ => v.show(self.format.get()),
        }
    }

    /// What follows the last result, when the expression starts with it.
    fn after_result<'a>(&self, text: &'a str) -> Option<&'a str> {
        let shown = self.show(self.ctx.borrow().ans.as_ref()?);
        // more digits make it another number; after 1×10³ so does ⁰
        let longer = if shown.ends_with(|c| "⁰¹²³⁴⁵⁶⁷⁸⁹".contains(c)) { "⁰¹²³⁴⁵⁶⁷⁸⁹" } else { ".,_" };
        text.strip_prefix(&shown).filter(|r| !r.starts_with(|c: char| c.is_ascii_alphanumeric() || longer.contains(c)))
    }

    fn evaluate(&self, ctx: &mut Context) -> Result<Num, eval::Error> {
        let text = self.entry.text();
        // the last result, typed on: use its full precision. The brackets
        // make the square of a result of −3 nine, not −(3²)
        if let Some(rest) = self.after_result(&text) {
            return eval::evaluate(&format!("(_){rest}"), ctx);
        }
        eval::evaluate(&text, ctx)
    }

    /// The current expression's value, if it has one.
    pub fn value(&self) -> Option<Num> {
        let mut ctx = self.ctx.borrow().clone();
        self.evaluate(&mut ctx).ok()
    }

    /// The preview below the expression, the readouts and the bits.
    fn refresh(&self) {
        let text = self.entry.text();
        // long expressions get smaller type
        if text.chars().count() > 16 { self.entry.add_css_class("small") } else { self.entry.remove_css_class("small") }
        self.preview.remove_css_class("error");
        let value = self.value();
        let preview = match &value {
            Some(v) if self.shown.borrow().is_none() => format!("= {}", self.show(v)),
            _ => String::new(),
        };
        // just a number needs no preview
        let trivial = text.chars().all(|c| c.is_ascii_alphanumeric() || c == '.');
        self.preview.set_label(if preview.is_empty() || trivial && !text.chars().any(|c| c.is_alphabetic()) { " " } else { &preview });
        if self.mode.get() == Mode::Programming {
            self.refresh_bits(value.as_ref());
        }
    }

    fn refresh_bits(&self, value: Option<&Num>) {
        let bits = self.ctx.borrow().bits;
        let word = value.and_then(|v| eval::to_word(v, bits));
        for (base, label) in &self.readouts {
            let text = match (word, value) {
                (Some(_), Some(v)) if *base == 10 => v.show(Format::Fixed),
                (Some(w), _) => grouped(&in_base(w, *base), if *base == 8 { 3 } else { 4 }),
                _ => "–".into(),
            };
            label.set_label(&text);
        }
        for (i, b) in self.bits.iter().enumerate() {
            let set = word.is_some_and(|w| w >> i & 1 == 1);
            b.set_label(if set { "1" } else { "0" });
            if set { b.add_css_class("set") } else { b.remove_css_class("set") }
            b.set_visible((i as u32) < bits);
        }
    }

    fn toggle_bit(&self, bit: u32) {
        let bits = self.ctx.borrow().bits;
        let word = self.value().and_then(|v| eval::to_word(&v, bits)).unwrap_or(0);
        self.put_result(&Num::u64(word ^ 1 << bit));
    }

    fn put_result(&self, v: &Num) {
        self.ctx.borrow_mut().ans = Some(v.clone());
        let text = self.show(v);
        self.shown.replace(Some(text.clone()));
        self.entry.set_text(&text);
        self.entry.set_position(-1);
        self.refresh();
    }

    pub fn solve(&self) {
        let text = self.entry.text();
        if text.trim().is_empty() || self.shown.borrow().is_some() {
            return;
        }
        let mut ctx = self.ctx.borrow().clone();
        match self.evaluate(&mut ctx) {
            Ok(v) => {
                let text = match self.after_result(&text) {
                    Some(rest) if text.starts_with('−') && !rest.is_empty() => format!("({}){rest}", &text[..text.len() - rest.len()]),
                    _ => text.to_string(),
                };
                self.ctx.replace(ctx);
                self.add_history(&text, &v);
                self.put_result(&v);
            }
            Err(e) => {
                self.preview.set_label(&e.to_string());
                self.preview.add_css_class("error");
            }
        }
    }

    fn add_history(&self, expression: &str, v: &Num) {
        let result = self.show(v);
        let row = gtk::Box::new(gtk::Orientation::Vertical, 0);
        for (text, class) in [(expression, "expression"), (&format!("= {result}"), "result")] {
            let l = gtk::Label::builder().label(text).xalign(1.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).build();
            l.add_css_class(class);
            row.append(&l);
        }
        let row = gtk::ListBoxRow::builder().child(&row).tooltip_text("Use This Result").build();
        self.history.append(&row);
        while let Some(old) = self.history.row_at_index(200) {
            let _ = old;
            self.history.remove(&self.history.row_at_index(0).unwrap());
        }
        // clicking brings the result back
        let entry = self.entry.downgrade();
        let click = gtk::GestureClick::new();
        click.connect_released(move |_, _, _, _| {
            if let Some(e) = entry.upgrade() {
                let mut p = e.position();
                e.insert_text(&result, &mut p);
                e.grab_focus_without_selecting();
                e.set_position(p);
            }
        });
        row.add_controller(click);
        // after the new row is laid out
        let adj = self.history_view.vadjustment();
        glib::timeout_add_local_once(std::time::Duration::from_millis(50), move || adj.set_value(adj.upper()));
    }
}

/// `x` before `=`: an assignment, not a request for the result.
fn is_name(text: &str) -> bool {
    let t = text.trim();
    !t.is_empty() && t.chars().all(|c| c.is_alphanumeric() || c == '_') && t.chars().next().is_some_and(|c| c.is_alphabetic() && c != 'π')
}

fn in_base(v: u64, base: u32) -> String {
    match base {
        16 => format!("{v:X}"),
        8 => format!("{v:o}"),
        2 => format!("{v:b}"),
        _ => v.to_string(),
    }
}

/// Groups of `n` from the right, split by a thin space.
fn grouped(s: &str, n: usize) -> String {
    let len = s.len();
    s.chars().enumerate().flat_map(|(i, c)| ((len - i).is_multiple_of(n) && i > 0).then_some('\u{2009}').into_iter().chain([c])).collect()
}

/// The conversion page: a category and two linked amounts.
pub struct Converter {
    pub page: gtk::Box,
    pub category: gtk::DropDown,
    pub from: gtk::Entry,
    pub result: gtk::Label,
    pub from_unit: gtk::DropDown,
    pub to_unit: gtk::DropDown,
}

impl Converter {
    fn new(settings: &Settings) -> Converter {
        let names: Vec<&str> = CATEGORIES.iter().map(|c| c.name).collect();
        let category = gtk::DropDown::from_strings(&names);
        category.set_tooltip_text(Some("Category"));
        let from = gtk::Entry::builder().text("1").xalign(1.0).hexpand(true).has_frame(false).build();
        from.add_css_class("calc-entry");
        from.update_property(&[gtk::accessible::Property::Label("Amount")]);
        let result = gtk::Label::builder().xalign(1.0).selectable(true).wrap(true).wrap_mode(gtk::pango::WrapMode::Char).margin_end(12).build();
        result.add_css_class("title-1");
        let (from_unit, to_unit) = (gtk::DropDown::default(), gtk::DropDown::default());
        for d in [&from_unit, &to_unit] {
            d.set_halign(gtk::Align::End);
            d.add_css_class("flat");
        }
        let swap = gtk::Button::builder().label("⇅").tooltip_text("Swap Units").halign(gtk::Align::Center).build();
        swap.add_css_class("circular");

        let page = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(10).margin_start(18).margin_end(18).margin_top(12).margin_bottom(18).build();
        page.append(&category);
        let card = |a: &gtk::Widget, b: &gtk::DropDown| {
            let c = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).build();
            c.add_css_class("card");
            a.set_margin_top(12);
            b.set_margin_bottom(8);
            b.set_margin_end(8);
            c.append(a);
            c.append(b);
            c
        };
        page.append(&card(from.upcast_ref(), &from_unit));
        page.append(&swap);
        page.append(&card(result.upcast_ref(), &to_unit));

        let c = Converter { page, category, from, result, from_unit, to_unit };
        let update = c.updater();
        let u = update.clone();
        c.from.connect_changed(move |_| u());
        for d in [&c.from_unit, &c.to_unit] {
            let u = update.clone();
            d.connect_selected_notify(move |_| u());
        }
        let (a, b, u) = (c.from_unit.clone(), c.to_unit.clone(), update);
        let fill = move |i: u32| {
            let names: Vec<String> = CATEGORIES[i as usize].units.iter().map(|u| format!("{} ({})", u.name, u.symbol)).collect();
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            a.set_model(Some(&gtk::StringList::new(&names)));
            b.set_model(Some(&gtk::StringList::new(&names)));
            a.set_selected(0);
            b.set_selected(1);
            u();
        };
        fill(0);
        c.category.connect_selected_notify(move |d| fill(d.selected()));
        let (a, b) = (c.from_unit.clone(), c.to_unit.clone());
        swap.connect_clicked(move |_| {
            let (x, y) = (a.selected(), b.selected());
            a.set_selected(y);
            b.set_selected(x);
        });
        let _ = settings;
        c
    }

    fn updater(&self) -> Rc<dyn Fn()> {
        let (category, from, result, a, b) = (self.category.clone(), self.from.clone(), self.result.clone(), self.from_unit.clone(), self.to_unit.clone());
        Rc::new(move || {
            let units = CATEGORIES[category.selected() as usize].units;
            let (Some(x), Some(y)) = (units.get(a.selected() as usize), units.get(b.selected() as usize)) else { return };
            // the amount can be an expression: 3×12
            match eval::evaluate(&from.text(), &mut Context::default()) {
                Ok(v) => result.set_label(&units::convert(&v, x, y).show(Format::Automatic)),
                Err(_) => result.set_label("–"),
            }
        })
    }

    fn focus(&self) {
        self.from.grab_focus();
    }
}
