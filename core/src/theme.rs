//! Colour themes: the built-in ones, checking a theme someone wrote or uploaded, and working out
//! every colour the screen needs from the few a theme names.

use crate::lang::{ltr, Lang};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The colours a theme names, for light or for dark.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Mode {
    pub page: String,
    pub card: String,
    pub text: String,
    pub muted: String,
    pub header: String,
    pub accent: String,
    /// Exactly five, used in this order.
    pub charts: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Theme {
    pub name: String,
    pub light: Mode,
    pub dark: Mode,
}

/// A theme ready for the screen: CSS variables for both modes.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Resolved {
    pub id: String,
    pub built_in: bool,
    pub theme: Theme,
    pub light: BTreeMap<String, String>,
    pub dark: BTreeMap<String, String>,
    /// Colour pairs that will be hard to read.
    pub warnings: Vec<String>,
}

/// What a theme file may leave out is filled in from the default theme.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct ModeInput {
    page: Option<String>,
    card: Option<String>,
    text: Option<String>,
    muted: Option<String>,
    header: Option<String>,
    accent: Option<String>,
    charts: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    name: String,
    light: Option<ModeInput>,
    dark: Option<ModeInput>,
}

pub const DEFAULT_ID: &str = "petrol";
const MAX_BYTES: usize = 20_000;

fn mode(page: &str, card: &str, text: &str, muted: &str, header: &str, accent: &str, charts: [&str; 5]) -> Mode {
    Mode {
        page: page.into(),
        card: card.into(),
        text: text.into(),
        muted: muted.into(),
        header: header.into(),
        accent: accent.into(),
        charts: charts.map(String::from).to_vec(),
    }
}

pub fn built_in() -> Vec<Theme> {
    vec![
        Theme {
            name: "Petrol".into(),
            light: mode("#ece7db", "#fbf8f0", "#1c2b33", "#596970", "#1f3a44", "#e3a83b", ["#3d66b0", "#c25a2c", "#008768", "#b5830a", "#a44a72"]),
            dark: mode("#0f191e", "#18272e", "#efe8d6", "#9db0b5", "#0a1216", "#e3a83b", ["#6a8fd8", "#d9703f", "#17a07c", "#b8891c", "#c56b93"]),
        },
        Theme {
            name: "Forest".into(),
            light: mode("#eae8da", "#fbf9f1", "#202b22", "#5a675a", "#27402f", "#d9a441", ["#2f7d4f", "#3c6fb0", "#b9602a", "#8d4f86", "#a8820a"]),
            dark: mode("#101912", "#1a2720", "#ece9d9", "#9fb1a2", "#0b120d", "#d9a441", ["#3f9e68", "#6690d6", "#cf7a45", "#b878b0", "#ac8c22"]),
        },
        Theme {
            name: "Brick".into(),
            light: mode("#eee4d8", "#fcf7f0", "#2e211d", "#6e5c54", "#4a2a22", "#e0a33a", ["#b04a32", "#2f6fb0", "#b07f0c", "#7a5aa8", "#5f8a2e"]),
            dark: mode("#1c1412", "#2a1f1c", "#f1e6da", "#baa59b", "#130d0b", "#e0a33a", ["#d8694e", "#5b97d6", "#b58a1e", "#a688d4", "#7fa343"]),
        },
        Theme {
            name: "Graphite".into(),
            light: mode("#e9e9e5", "#fbfbf9", "#212529", "#5f666d", "#2b2f33", "#d9a441", ["#3b6fb6", "#c4651f", "#00846a", "#a87d00", "#96589f"]),
            dark: mode("#181a1d", "#23272b", "#ecedee", "#a3aab1", "#101113", "#d9a441", ["#5d93da", "#d5772f", "#14a184", "#b69022", "#b77cc4"]),
        },
    ]
}

type Rgb = [u8; 3];

/// Only `#rrggbb` is accepted, so a theme can't smuggle anything else into the page's styles.
fn rgb(colour: &str) -> Option<Rgb> {
    let hex = colour.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let at = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some([at(0)?, at(2)?, at(4)?])
}

fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    std::array::from_fn(|i| (a[i] as f64 + (b[i] as f64 - a[i] as f64) * t).round() as u8)
}

fn luminance(c: Rgb) -> f64 {
    let linear = |v: u8| {
        let v = v as f64 / 255.0;
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(c[0]) + 0.7152 * linear(c[1]) + 0.0722 * linear(c[2])
}

fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

const BLACK: Rgb = [0, 0, 0];
const WHITE: Rgb = [255, 255, 255];
const DARK_INK: Rgb = [28, 43, 51];
const LIGHT_INK: Rgb = [251, 248, 240];

fn readable_on(background: Rgb) -> Rgb {
    if contrast(background, DARK_INK) >= contrast(background, LIGHT_INK) {
        DARK_INK
    } else {
        LIGHT_INK
    }
}

/// Every colour of a mode, parsed. Fails on the first that isn't `#rrggbb`.
struct Parsed {
    page: Rgb,
    card: Rgb,
    text: Rgb,
    muted: Rgb,
    header: Rgb,
    accent: Rgb,
    charts: [Rgb; 5],
}

fn parsed(m: &Mode, which: &str) -> Result<Parsed, String> {
    let one = |field: &str, value: &str| {
        rgb(value).ok_or_else(|| format!("{which}.{field} is \"{}\". Colours are written as #rrggbb, such as #1f3a44.", value.chars().take(20).collect::<String>()))
    };
    if m.charts.len() != 5 {
        return Err(format!("{which}.charts needs exactly 5 colours."));
    }
    let mut charts = [BLACK; 5];
    for (i, c) in m.charts.iter().enumerate() {
        charts[i] = one("charts", c)?;
    }
    Ok(Parsed {
        page: one("page", &m.page)?,
        card: one("card", &m.card)?,
        text: one("text", &m.text)?,
        muted: one("muted", &m.muted)?,
        header: one("header", &m.header)?,
        accent: one("accent", &m.accent)?,
        charts,
    })
}

/// The sky behind the drop screen, in seven bands: the header colour, warming through the third
/// chart colour to the accent. Going through a third colour keeps the middle from turning muddy.
fn scene(light: &Parsed) -> Vec<(String, String)> {
    let middle = mix(mix(light.header, light.charts[2], 0.45), WHITE, 0.08);
    let bands = [
        mix(light.header, BLACK, 0.35),
        mix(light.header, BLACK, 0.18),
        light.header,
        mix(light.header, middle, 0.5),
        middle,
        mix(middle, light.accent, 0.5),
        mix(light.accent, middle, 0.12),
    ];
    let mut out: Vec<(String, String)> = bands.iter().enumerate().map(|(i, &c)| (format!("--sky{}", i + 1), hex(c))).collect();
    out.push(("--sun".into(), hex(mix(light.accent, WHITE, 0.72))));
    out.push(("--hill-far".into(), hex(mix(light.header, WHITE, 0.08))));
    out.push(("--hill-near".into(), hex(mix(light.header, BLACK, 0.4))));
    out
}

fn variables(m: &Parsed, dark: bool, scene: &[(String, String)]) -> BTreeMap<String, String> {
    let mut v: BTreeMap<String, String> = scene.iter().cloned().collect();
    let mut set = |name: &str, c: Rgb| v.insert(name.to_string(), hex(c));
    set("--ground", m.page);
    set("--sheet", m.card);
    set("--ink", m.text);
    set("--soft", m.muted);
    set("--bar", m.header);
    set("--bar-ink", readable_on(m.header));
    set("--press", m.accent);
    set("--press-ink", readable_on(m.accent));
    set("--press-deep", mix(m.accent, BLACK, 0.2));
    set("--press-light", mix(m.accent, WHITE, 0.35));
    set("--rule", mix(m.card, m.text, 0.13));
    set("--track", mix(m.card, m.text, if dark { 0.1 } else { 0.11 }));
    set("--edge", if dark { mix(m.page, BLACK, 0.5) } else { m.text });
    set("--fill", m.charts[2]);
    for (i, &c) in m.charts.iter().enumerate() {
        set(&format!("--c{}", i + 1), c);
    }
    v
}

fn warnings(m: &Parsed, which: &str) -> Vec<String> {
    let mut out = Vec::new();
    if contrast(m.text, m.card) < 4.5 {
        out.push(format!("{which}: text is hard to read on the cards."));
    }
    if contrast(m.muted, m.card) < 3.0 {
        out.push(format!("{which}: muted text is hard to read on the cards."));
    }
    let faint: Vec<String> = m.charts.iter().enumerate().filter(|(_, &c)| contrast(c, m.card) < 2.0).map(|(i, _)| (i + 1).to_string()).collect();
    if !faint.is_empty() {
        out.push(format!("{which}: chart colour {} barely shows on the cards.", faint.join(", ")));
    }
    out
}

/// A warning in the chosen language. The English is the key.
pub fn warning_in(warning: &str, lang: Lang) -> String {
    let (Lang::Ar, Some((mode, what))) = (lang, warning.split_once(": ")) else { return warning.into() };
    let mode = if mode == "Light" { "الوضع الفاتح" } else { "الوضع الداكن" };
    let what = if let Some(rest) = what.strip_prefix("chart colour ") {
        format!("ألوان الرسم {} تكاد لا تظهر على البطاقات.", ltr(rest.split(" barely").next().unwrap_or_default()))
    } else if what.starts_with("muted") {
        "النص الثانوي صعب القراءة على البطاقات.".into()
    } else {
        "النص صعب القراءة على البطاقات.".into()
    };
    format!("{mode}: {what}")
}

/// A file name made from the theme's name: letters and digits joined by hyphens.
pub fn slug(name: &str) -> String {
    let words: Vec<String> = name.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect();
    if words.is_empty() {
        "theme".into()
    } else {
        words.join("-")
    }
}

pub fn resolve(theme: &Theme, built_in: bool) -> Result<Resolved, String> {
    let light = parsed(&theme.light, "light")?;
    let dark = parsed(&theme.dark, "dark")?;
    let scene = scene(&light);
    let mut notes = warnings(&light, "Light");
    notes.extend(warnings(&dark, "Dark"));
    Ok(Resolved {
        id: slug(&theme.name),
        built_in,
        theme: theme.clone(),
        light: variables(&light, false, &scene),
        dark: variables(&dark, true, &scene),
        warnings: notes,
    })
}

fn fill(input: ModeInput, base: Mode) -> Mode {
    let mut charts = input.charts.unwrap_or_default();
    // Fewer than five are topped up from the base; more is left for the check to refuse.
    let have = charts.len();
    charts.extend(base.charts.into_iter().skip(have));
    Mode {
        page: input.page.unwrap_or(base.page),
        card: input.card.unwrap_or(base.card),
        text: input.text.unwrap_or(base.text),
        muted: input.muted.unwrap_or(base.muted),
        header: input.header.unwrap_or(base.header),
        accent: input.accent.unwrap_or(base.accent),
        charts,
    }
}

/// Reads a theme written by a person or an AI, filling in what it leaves out.
pub fn parse(json: &str) -> Result<Theme, String> {
    if json.len() > MAX_BYTES {
        return Err("That file is too large to be a theme.".into());
    }
    let input: Input = serde_json::from_str(json.trim_start_matches('\u{feff}')).map_err(|e| format!("This isn't a theme sheet-dash understands: {e}"))?;
    let name = input.name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
        return Err("A theme needs a name of 1 to 40 characters.".into());
    }
    let mut base = built_in().swap_remove(0);
    let light = fill(input.light.unwrap_or_default(), base.light.clone());
    // Without dark colours, keep the default dark page and follow the light theme's header and accent.
    if let (Some(header), Some(accent)) = (rgb(&light.header), rgb(&light.accent)) {
        base.dark.header = hex(mix(header, BLACK, 0.6));
        base.dark.accent = hex(accent);
        let lifted: Vec<String> = light.charts.iter().filter_map(|c| rgb(c)).map(|c| hex(mix(c, WHITE, 0.18))).collect();
        if lifted.len() == 5 {
            base.dark.charts = lifted;
        }
    }
    let dark = fill(input.dark.unwrap_or_default(), base.dark);
    let theme = Theme { name, light, dark };
    resolve(&theme, false)?;
    Ok(theme)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_themes_resolve_without_warnings() {
        for t in built_in() {
            let r = resolve(&t, true).unwrap();
            assert!(r.warnings.is_empty(), "{}: {:?}", t.name, r.warnings);
            assert_eq!(r.light["--sheet"], t.light.card);
        }
        assert_eq!(built_in()[0].name.to_lowercase(), DEFAULT_ID);
    }

    #[test]
    fn a_partial_theme_is_filled_in() {
        let t = parse(r##"{"name":" My  Theme ","light":{"header":"#112233","charts":["#ff0000"]}}"##).unwrap();
        assert_eq!(t.name, "My Theme");
        assert_eq!(slug(&t.name), "my-theme");
        assert_eq!(t.light.header, "#112233");
        assert_eq!(t.light.charts[0], "#ff0000");
        assert_eq!(t.light.charts.len(), 5);
        assert_ne!(t.dark.header, built_in()[0].dark.header);
    }

    #[test]
    fn anything_but_a_plain_colour_is_refused() {
        for bad in ["red", "#fff", "#12345g", "url(http://x)", "#000000;} body{"] {
            let json = format!(r#"{{"name":"x","light":{{"page":{}}}}}"#, serde_json::to_string(bad).unwrap());
            assert!(parse(&json).is_err(), "{bad}");
        }
        assert!(parse(r##"{"name":"x","background":"#000000"}"##).is_err(), "unknown fields");
        assert!(parse(r##"{"name":""}"##).is_err());
        assert!(parse("not json").is_err());
    }

    #[test]
    fn unreadable_colours_are_warned_about() {
        let t = parse(r##"{"name":"faint","light":{"text":"#fbf8f0"}}"##).unwrap();
        assert!(resolve(&t, false).unwrap().warnings.iter().any(|w| w.contains("text")));
    }

    #[test]
    fn slugs_cannot_leave_the_folder() {
        assert_eq!(slug(r"..\..\evil"), "evil");
        assert_eq!(slug("///"), "theme");
    }
}
