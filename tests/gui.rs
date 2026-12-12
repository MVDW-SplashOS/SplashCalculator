//! The window under Xvfb, driven like a user would.
//! Run: `env -u WAYLAND_DISPLAY GDK_BACKEND=x11 dbus-run-session -- xvfb-run -a cargo test --test gui`

use adw::prelude::*;
use gtk::{gio, glib};
use splash_calculator::gui::{self, Mode, Window};
use splash_calculator::ui;

fn settle(ms: u64) {
    let ctx = glib::MainContext::default();
    let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
    while std::time::Instant::now() < end {
        while ctx.iteration(false) {}
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// `SPLASH_SHOTS=<dir>`: keep pictures of the windows.
fn shot(w: &impl IsA<gtk::Widget>, name: &str) {
    if let Some(dir) = std::env::var_os("SPLASH_SHOTS") {
        let path = std::path::Path::new(&dir).join(format!("{name}.png"));
        w.queue_draw();
        assert!((0..40).any(|_| {
            settle(50);
            ui::screenshot(w, &path)
        }));
    }
}

/// Warnings and criticals from GTK fail the test.
fn strict() {
    glib::log_set_writer_func(|level, fields| {
        if matches!(level, glib::LogLevel::Critical | glib::LogLevel::Warning) {
            let msg = fields.iter().find(|f| f.key() == "MESSAGE").and_then(|f| f.value_str()).unwrap_or("").to_string();
            // the test display has neither portals nor a full icon theme setup
            if !["portal", "Vulkan", "EGL", "a11y", "accessib", "dconf"].iter().any(|s| msg.contains(s)) {
                eprintln!("GTK complained: {msg}");
                std::process::abort();
            }
        }
        glib::LogWriterOutput::Handled
    });
}

fn find(w: &gtk::Widget, label: &str) -> Option<gtk::Button> {
    if let Some(b) = w.downcast_ref::<gtk::Button>().filter(|b| b.is_mapped() && b.label().as_deref() == Some(label)) {
        return Some(b.clone());
    }
    let mut c = w.first_child();
    while let Some(x) = c {
        if let Some(b) = find(&x, label) {
            return Some(b);
        }
        c = x.next_sibling();
    }
    None
}

fn press(w: &Window, keys: &[&str]) {
    for k in keys {
        find(w.window.upcast_ref(), k).unwrap_or_else(|| panic!("no key {k}")).emit_clicked();
    }
}

fn rows(w: &Window) -> i32 {
    (0..).find(|i| w.history.row_at_index(*i).is_none()).unwrap()
}

fn main() {
    strict();
    // settings must not come from, or go to, the real home
    let home = std::env::temp_dir().join(format!("splash-calculator-{}", std::process::id()));
    std::env::set_var("XDG_CONFIG_HOME", &home);
    adw::init().expect("a display");
    let app = adw::Application::builder().application_id("com.splashos.Calculator.Test").flags(gio::ApplicationFlags::NON_UNIQUE).build();
    app.connect_startup(gui::startup);
    app.register(gio::Cancellable::NONE).unwrap();
    let w = Window::new(&app);
    w.window.present();
    settle(300);

    // basic: live preview, then the result
    press(&w, &["1", "2", "×", "3", "+", "4"]);
    assert_eq!(w.entry.text(), "12×3+4");
    assert_eq!(w.preview.label(), "= 40");
    press(&w, &["="]);
    assert_eq!((w.entry.text().as_str(), rows(&w)), ("40", 1));
    // an operator goes on with the result, a digit starts over
    press(&w, &["÷", "8", "="]);
    assert_eq!(w.entry.text(), "5");
    press(&w, &["7", "="]);
    assert_eq!(w.entry.text(), "7");
    // a third, times three, at full precision
    press(&w, &["C", "1", "÷", "3", "="]);
    assert_eq!(w.entry.text(), "0.333333333333333");
    press(&w, &["×", "3", "="]);
    assert_eq!(w.entry.text(), "1");
    // the square of a negative result
    press(&w, &["C", "2", "−", "5", "=", "x²", "="]);
    assert_eq!(w.entry.text(), "9");
    // errors are said, and go away
    press(&w, &["C", "1", "÷", "0", "="]);
    assert_eq!(w.preview.label(), "Division by zero is undefined");
    assert!(w.preview.has_css_class("error"));
    press(&w, &["C", "2", "0", "0", "+", "1", "0", "%"]);
    assert_eq!(w.preview.label(), "= 220");
    assert!(!w.preview.has_css_class("error"));
    settle(150);
    shot(&w.window, "basic");

    w.set_mode(Mode::Advanced);
    settle(300);
    press(&w, &["C", "sin", "3", "0"]);
    assert_eq!(w.preview.label(), "= 0.5");
    press(&w, &["+", "|x|", "−", "2"]);
    assert_eq!(w.entry.text(), "sin 30+|−2|");
    assert_eq!(w.preview.label(), "= 2.5");
    shot(&w.window, "advanced");

    w.set_mode(Mode::Programming);
    settle(300);
    w.entry.set_text("");
    w.insert("0xff and 0x3c");
    assert_eq!(w.preview.label(), "= 60");
    w.solve();
    settle(200);
    shot(&w.window, "programming");

    w.set_mode(Mode::Conversion);
    settle(300);
    w.converter.from.set_text("3×2");
    assert_eq!(w.converter.result.label(), "6000");
    let temperature = 2;
    w.converter.category.set_selected(temperature);
    w.converter.from.set_text("100");
    assert_eq!(w.converter.result.label(), "212");
    find(w.window.upcast_ref(), "⇅").unwrap().emit_clicked();
    assert_eq!(w.converter.result.label(), "37.7777777777778");
    settle(200);
    shot(&w.window, "conversion");

    // remembered
    w.window.close();
    settle(100);
    let w = Window::new(&app);
    w.window.present();
    settle(100);
    assert!(w.converter.page.is_mapped());
    w.window.close();
    settle(100);
    let _ = std::fs::remove_dir_all(home);
    println!("gui: all passed");
}
