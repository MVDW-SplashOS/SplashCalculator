//! Unit conversion: every unit is `factor` of its category's base unit
//! (temperatures also have an offset).

use crate::number::Num;

pub struct Unit {
    pub name: &'static str,
    pub symbol: &'static str,
    /// as a fraction, so 5/9 and 1/3 stay exact
    num: &'static str,
    den: &'static str,
    /// added after scaling: 0 °C = 273.15 K
    offset: &'static str,
}

pub struct Category {
    pub name: &'static str,
    pub units: &'static [Unit],
}

const fn u(name: &'static str, symbol: &'static str, num: &'static str) -> Unit {
    Unit { name, symbol, num, den: "1", offset: "0" }
}

const fn r(name: &'static str, symbol: &'static str, num: &'static str, den: &'static str) -> Unit {
    Unit { name, symbol, num, den, offset: "0" }
}

pub const CATEGORIES: &[Category] = &[
    Category {
        name: "Length",
        units: &[
            u("Kilometers", "km", "1000"),
            u("Meters", "m", "1"),
            u("Centimeters", "cm", "0.01"),
            u("Millimeters", "mm", "0.001"),
            u("Micrometers", "μm", "0.000001"),
            u("Miles", "mi", "1609.344"),
            u("Yards", "yd", "0.9144"),
            u("Feet", "ft", "0.3048"),
            u("Inches", "in", "0.0254"),
            u("Nautical Miles", "nmi", "1852"),
            u("Astronomical Units", "au", "149597870700"),
            u("Light Years", "ly", "9460730472580800"),
        ],
    },
    Category {
        name: "Weight",
        units: &[
            u("Kilograms", "kg", "1"),
            u("Grams", "g", "0.001"),
            u("Milligrams", "mg", "0.000001"),
            u("Tonnes", "t", "1000"),
            u("Pounds", "lb", "0.45359237"),
            u("Ounces", "oz", "0.028349523125"),
            u("Stones", "st", "6.35029318"),
        ],
    },
    Category {
        name: "Temperature",
        units: &[
            Unit { name: "Celsius", symbol: "°C", num: "1", den: "1", offset: "273.15" },
            // 0 °F = 459.67 * 5/9 K
            Unit { name: "Fahrenheit", symbol: "°F", num: "5", den: "9", offset: "fahrenheit" },
            u("Kelvin", "K", "1"),
        ],
    },
    Category {
        name: "Area",
        units: &[
            u("Square Meters", "m²", "1"),
            u("Square Kilometers", "km²", "1000000"),
            u("Square Centimeters", "cm²", "0.0001"),
            u("Hectares", "ha", "10000"),
            u("Acres", "ac", "4046.8564224"),
            u("Square Miles", "mi²", "2589988.110336"),
            u("Square Feet", "ft²", "0.09290304"),
            u("Square Inches", "in²", "0.00064516"),
        ],
    },
    Category {
        name: "Volume",
        units: &[
            u("Liters", "L", "1"),
            u("Milliliters", "mL", "0.001"),
            u("Cubic Meters", "m³", "1000"),
            u("US Gallons", "gal", "3.785411784"),
            u("US Cups", "cup", "0.2365882365"),
            u("US Fluid Ounces", "fl oz", "0.0295735295625"),
            u("Tablespoons", "tbsp", "0.015"),
            u("Teaspoons", "tsp", "0.005"),
            u("Imperial Gallons", "imp gal", "4.54609"),
            u("Imperial Pints", "imp pt", "0.56826125"),
        ],
    },
    Category {
        name: "Speed",
        units: &[
            r("Kilometers per Hour", "km/h", "5", "18"),
            u("Meters per Second", "m/s", "1"),
            u("Miles per Hour", "mph", "0.44704"),
            r("Knots", "kn", "1852", "3600"),
            u("Speed of Light", "c", "299792458"),
        ],
    },
    Category {
        name: "Duration",
        units: &[
            u("Seconds", "s", "1"),
            u("Milliseconds", "ms", "0.001"),
            u("Minutes", "min", "60"),
            u("Hours", "h", "3600"),
            u("Days", "d", "86400"),
            u("Weeks", "wk", "604800"),
            u("Years", "y", "31557600"),
        ],
    },
    Category {
        name: "Digital Storage",
        units: &[
            u("Bytes", "B", "8"),
            u("Bits", "b", "1"),
            u("Kilobytes", "kB", "8000"),
            u("Megabytes", "MB", "8000000"),
            u("Gigabytes", "GB", "8000000000"),
            u("Terabytes", "TB", "8000000000000"),
            u("Kibibytes", "KiB", "8192"),
            u("Mebibytes", "MiB", "8388608"),
            u("Gibibytes", "GiB", "8589934592"),
            u("Tebibytes", "TiB", "8796093022208"),
        ],
    },
    Category {
        name: "Energy",
        units: &[
            u("Joules", "J", "1"),
            u("Kilojoules", "kJ", "1000"),
            u("Kilocalories", "kcal", "4184"),
            u("Kilowatt Hours", "kWh", "3600000"),
            u("Electronvolts", "eV", "1.602176634e-19"),
        ],
    },
    Category {
        name: "Pressure",
        units: &[
            u("Bar", "bar", "100000"),
            u("Pascals", "Pa", "1"),
            u("Kilopascals", "kPa", "1000"),
            u("Atmospheres", "atm", "101325"),
            u("Pounds per Square Inch", "psi", "6894.757293168"),
        ],
    },
];

fn n(s: &str) -> Num {
    if s == "fahrenheit" {
        return n("459.67").mul(&Num::int(5)).div(&Num::int(9));
    }
    Num::parse(s, 10).expect("unit table")
}

pub fn convert(value: &Num, from: &Unit, to: &Unit) -> Num {
    // multiply before dividing: exact for the usual fractions
    let base = value.mul(&n(from.num)).div(&n(from.den)).add(&n(from.offset));
    base.sub(&n(to.offset)).mul(&n(to.den)).div(&n(to.num))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::number::Format;

    fn conv(v: &str, cat: &str, from: &str, to: &str) -> String {
        let c = CATEGORIES.iter().find(|c| c.name == cat).unwrap();
        let f = |s: &str| c.units.iter().find(|u| u.symbol == s).unwrap_or_else(|| panic!("{s}"));
        convert(&n(v), f(from), f(to)).show(Format::Automatic)
    }

    #[test]
    fn known_values() {
        assert_eq!(conv("1", "Length", "mi", "km"), "1.609344");
        assert_eq!(conv("12", "Length", "in", "ft"), "1");
        assert_eq!(conv("100", "Temperature", "°C", "°F"), "212");
        assert_eq!(conv("-40", "Temperature", "°F", "°C"), "−40");
        assert_eq!(conv("0", "Temperature", "K", "°C"), "−273.15");
        assert_eq!(conv("32", "Temperature", "°F", "°C"), "0");
        assert_eq!(conv("36", "Speed", "km/h", "m/s"), "10");
        assert_eq!(conv("1", "Digital Storage", "GiB", "MiB"), "1024");
        assert_eq!(conv("16", "Weight", "oz", "lb"), "1");
    }

    #[test]
    fn every_unit_round_trips() {
        for c in CATEGORIES {
            for a in c.units {
                for b in c.units {
                    let back = convert(&convert(&n("12.5"), a, b), b, a);
                    assert_eq!(back.show(Format::Automatic), "12.5", "{} {}", a.name, b.name);
                }
            }
        }
    }
}
