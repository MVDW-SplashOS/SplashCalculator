use adw::prelude::*;
use splash_calculator::{gui, ui, APP_ID};

fn main() -> gtk::glib::ExitCode {
    let app = ui::application(APP_ID, Default::default());
    app.connect_startup(gui::startup);
    app.connect_activate(|app| gui::Window::new(app).window.present());
    app.run()
}
