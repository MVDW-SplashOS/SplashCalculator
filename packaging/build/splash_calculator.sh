# splash-calculator - SplashOS Calculator. Needs gtk4, splash_adwaita.
# Crates are vendored in the release tarball: offline build.
export CARGO_HOME="$PWD/.cargo-home"
cargo build --release --offline

install -v -D -m755 target/release/splash-calculator /usr/bin/splash-calculator
install -v -D -m644 data/com.splashos.Calculator.desktop /usr/share/applications/com.splashos.Calculator.desktop
install -v -D -m644 data/com.splashos.Calculator.svg /usr/share/icons/hicolor/scalable/apps/com.splashos.Calculator.svg

# an older cache would hide the icon
gtk4-update-icon-cache -qtf /usr/share/icons/hicolor
