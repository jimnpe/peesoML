//! Durations ("an hour and a half", "2 years, 3 months") and amounts with a unit ("512 GB",
//! "3.5 miles"). Follows Duckling's English duration, distance, volume, quantity and
//! temperature rules (BSD 3-Clause, see THIRD_PARTY_NOTICES.md); data sizes are added here.

use crate::number;
use crate::token::{Token, say};

/// A length of time. Months are kept apart from seconds: they have no fixed length.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Duration {
    pub months: f64,
    pub seconds: f64,
    /// Its smallest named unit, in seconds (a month counts 30 days, a year 365).
    pub grain: u32,
}

pub const DAY: u32 = 86_400;
pub const MONTH: u32 = 30 * DAY;
pub const YEAR: u32 = 365 * DAY;

/// Unit names: (names, months, seconds).
const TIMES: [(&str, f64, f64); 9] = [
    ("second|seconds|sec|secs|s", 0.0, 1.0),
    ("minute|minutes|min|mins|m", 0.0, 60.0),
    ("hour|hours|hr|hrs|h", 0.0, 3600.0),
    ("day|days", 0.0, 86_400.0),
    ("week|weeks|wk|wks", 0.0, 604_800.0),
    ("fortnight|fortnights", 0.0, 1_209_600.0),
    ("month|months", 1.0, 0.0),
    ("quarter|quarters|qtr|qtrs", 3.0, 0.0),
    ("year|years|yr|yrs", 12.0, 0.0),
];

fn time_unit(t: &[Token], i: usize) -> Option<(f64, f64, usize)> {
    match t.get(i)? {
        Token::Sign('"') => Some((0.0, 1.0, i + 1)),
        Token::Sign('\'') => Some((0.0, 60.0, i + 1)),
        _ => TIMES.iter().find_map(|(names, m, s)| say(t, i, names).map(|j| (*m, *s, j))),
    }
}

/// `n` of a unit; half a month is 15 days.
fn times(n: f64, (m, s): (f64, f64)) -> Duration {
    let months = (n * m).floor();
    let rest = n * m - months;
    Duration { months, seconds: n * s + rest * f64::from(MONTH), grain: if rest > 0.0 { DAY } else if m >= 12.0 { YEAR } else if m > 0.0 { MONTH * m as u32 } else { s as u32 } }
}

fn one(t: &[Token], i: usize) -> Option<(Duration, usize)> {
    // "half an hour", "half a day", "a quarter of an hour", "three quarters of an hour"
    let share = [("half a|an", 0.5), ("half", 0.5), ("a quarter of an|a", 0.25), ("three quarters of an|a", 0.75)];
    if let Some((f, j)) = share.iter().find_map(|(w, f)| say(t, i, w).map(|j| (*f, j))) {
        let (m, s, j) = time_unit(t, j)?;
        return Some((times(f, (m, s)), j));
    }
    let (n, j) = match say(t, i, "a|an").filter(|j| time_unit(t, *j).is_some_and(|u| t[*j].word().len() > 1 && u.2 > *j)) {
        Some(j) => (1.0, j),
        None => {
            // "one and two quarters of hour"
            let (n, j) = number::at(t, i).filter(|n| n.0 >= 0.0)?;
            let two = say(t, j, "and two quarter|quarters").map(|k| (n + 0.5, k));
            two.unwrap_or((n, j))
        }
    };
    let j = say(t, j, "more|additional|extra|less|fewer|of").unwrap_or(j);
    let (m, s, j) = time_unit(t, j)?;
    if t[j - 1].word().len() == 1 && !matches!(t.get(j - 2), Some(Token::Digits(..))) {
        return None;
    }
    let mut d = times(n, (m, s));
    let mut j = j;
    if let Some(k) = say(t, j, "and a|an half").or_else(|| say(t, j, "and half")) {
        d = times(n + 0.5, (m, s));
        j = k;
    } else if s == 3600.0 {
        // "1 hour thirty", "2 hours and ten"
        let k = say(t, j, "and").unwrap_or(j);
        if let Some((x, e)) = number::at(t, k).filter(|(x, e)| *x > 0.0 && *x < 60.0 && x.fract() == 0.0 && time_unit(t, *e).is_none()) {
            d.seconds += x * 60.0;
            d.grain = 60;
            j = e;
        }
    }
    Some((d, j))
}

/// The duration that starts at `i`: units of falling size add up.
pub fn duration(t: &[Token], i: usize) -> Option<(Duration, usize)> {
    let (mut d, mut j) = one(t, i)?;
    loop {
        let mut k = j;
        if t.get(k) == Some(&Token::Sign(',')) {
            k += 1;
        }
        k = say(t, k, "and").unwrap_or(k);
        match one(t, k) {
            Some((e, n)) if e.grain < d.grain => {
                d = Duration { months: d.months + e.months, seconds: d.seconds + e.seconds, grain: e.grain };
                j = n;
            }
            _ => return Some((d, j)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    Length,
    Mass,
    Volume,
    Temperature,
    Data,
}

/// A number with a unit. `base` is the amount in metres, grams, litres or bytes; temperatures
/// have none, because degrees don't add up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Amount {
    pub value: f64,
    pub unit: &'static str,
    pub measure: Measure,
    pub base: Option<f64>,
}

use Measure::*;

/// Unit, its names, what it measures, and how much of the base unit it is.
const UNITS: [(&str, &str, Measure, f64); 34] = [
    ("Millimetre", "mm|millimeter|millimeters|millimetre|millimetres", Length, 0.001),
    ("Centimetre", "cm|cms|centimeter|centimeters|centimetre|centimetres", Length, 0.01),
    ("Metre", "meter|meters|metre|metres|m", Length, 1.0),
    ("Kilometre", "km|kms|kilometer|kilometers|kilometre|kilometres", Length, 1000.0),
    ("Inch", "inch|inches", Length, 0.0254),
    ("Foot", "foot|feet|ft", Length, 0.3048),
    ("Yard", "yard|yards|yd|yds", Length, 0.9144),
    ("Mile", "mile|miles|mi", Length, 1609.344),
    ("Milligram", "mg|mgs|milligram|milligrams", Mass, 0.001),
    ("Gram", "g|gs|gram|grams", Mass, 1.0),
    ("Kilogram", "kg|kgs|kilo|kilos|kilogram|kilograms", Mass, 1000.0),
    ("Tonne", "tonne|tonnes", Mass, 1e6),
    ("Pound", "lb|lbs|pound|pounds", Mass, 453.592_37),
    ("Ounce", "oz|ounce|ounces", Mass, 28.349_523_125),
    ("Millilitre", "ml|mls|milliliter|milliliters|millilitre|millilitres", Volume, 0.001),
    ("Litre", "l|liter|liters|litre|litres", Volume, 1.0),
    ("Hectolitre", "hectoliter|hectoliters|hectolitre|hectolitres", Volume, 100.0),
    ("Gallon", "gal|gals|gallon|gallons", Volume, 3.785_411_784),
    ("Cup", "cup|cups", Volume, 0.236_588_236_5),
    ("Pint", "pint|pints", Volume, 0.473_176_473),
    ("Teaspoon", "tsp|teaspoon|teaspoons", Volume, 0.004_928_921_594),
    ("Tablespoon", "tbsp|tablespoon|tablespoons", Volume, 0.014_786_764_781),
    ("Celsius", "celsius|centigrade|c", Temperature, 0.0),
    ("Fahrenheit", "fahrenheit|farenheit|f", Temperature, 0.0),
    ("Byte", "byte|bytes", Data, 1.0),
    ("Kilobyte", "kb|kilobyte|kilobytes", Data, 1e3),
    ("Megabyte", "mb|megabyte|megabytes", Data, 1e6),
    ("Gigabyte", "gb|gig|gigs|gigabyte|gigabytes", Data, 1e9),
    ("Terabyte", "tb|terabyte|terabytes", Data, 1e12),
    ("Petabyte", "pb|petabyte|petabytes", Data, 1e15),
    ("Kibibyte", "kib|kibibyte|kibibytes", Data, 1024.0),
    ("Mebibyte", "mib|mebibyte|mebibytes", Data, 1_048_576.0),
    ("Gibibyte", "gib|gibibyte|gibibytes", Data, 1_073_741_824.0),
    ("Tebibyte", "tib|tebibyte|tebibytes", Data, 1_099_511_627_776.0),
];

/// The amount that starts at `i`; smaller units of the same measure add up ("7 feet 10 inches").
pub fn amount(t: &[Token], i: usize) -> Option<(Amount, usize)> {
    let (mut sum, mut j) = part(t, i)?;
    loop {
        let k = if t.get(j) == Some(&Token::Sign(',')) { j + 1 } else { j };
        let k = say(t, k, "and").unwrap_or(k);
        match (sum.base, part(t, k)) {
            (Some(b), Some((Amount { value, unit, measure, base: Some(c) }, e))) if measure == sum.measure && value != 0.0 && c / value < b / sum.value => {
                sum = Amount { value: (b + c) / (c / value), unit, measure, base: Some(b + c) };
                j = e;
            }
            _ => return Some((sum, j)),
        }
    }
}

/// One number and unit. A one-letter unit counts only straight after digits.
fn part(t: &[Token], i: usize) -> Option<(Amount, usize)> {
    let (n, j) = match say(t, i, "a|an") {
        Some(j) if number::at(t, i).is_none() => (1.0, j),
        _ if say(t, i, "half").is_some() => (0.5, say(t, i, "half a|an").or_else(|| say(t, i, "half"))?),
        _ => number::at(t, i)?,
    };
    let degrees = say(t, j, "degrees|degree|deg").or_else(|| (t.get(j) == Some(&Token::Sign('°'))).then_some(j + 1));
    let k = degrees.unwrap_or(j);
    let unit = UNITS.iter().find_map(|u| say(t, k, u.1).map(|e| (u, e)));
    let Some((&(unit, _, measure, by), end)) = unit else {
        return degrees.map(|e| (Amount { value: n, unit: "Degree", measure: Temperature, base: None }, e));
    };
    let letter = t[k].word().len() == 1;
    if (letter && degrees.is_none() && !matches!(t.get(k.wrapping_sub(1)), Some(Token::Digits(..)))) || (measure == Temperature && letter && degrees.is_none()) {
        return None;
    }
    Some((Amount { value: n, unit, measure, base: (measure != Temperature).then_some(n * by) }, end))
}
