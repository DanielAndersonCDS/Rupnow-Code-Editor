//! Export / import of settings and themes as JSON files (any file name works).
use crate::settings::Settings;

/// Keys that make up the "look and feel" (a shareable theme).
const LOOK_KEYS: &[&str] = &[
    "flavor", "accent", "custom_accent", "editor_bg", "font_choice", "custom_font", "font_size", "ui_font_size", "ui_mono", "line_height",
    "ui_scale", "rounding", "syn", "ui", "ui_spacing", "border_width", "bg_image", "bg_opacity", "panel_alpha", "bg_fit", "app_icon",
    "show_gutter", "highlight_line", "tab_width",
];

/// JSON text for the whole configuration, or only the theme.
pub fn export_json(s: &Settings, theme_only: bool) -> String {
    let v = serde_json::to_value(s).unwrap_or(serde_json::Value::Null);
    let mut out = serde_json::Map::new();
    out.insert("rupnow".to_string(), serde_json::json!({ "kind": if theme_only { "theme" } else { "settings" }, "version": 1 }));
    if let Some(obj) = v.as_object() {
        for (k, val) in obj {
            if theme_only && !LOOK_KEYS.contains(&k.as_str()) {
                continue;
            }
            if k == "workspace" {
                continue;
            }
            out.insert(k.clone(), val.clone());
        }
    }
    serde_json::to_string_pretty(&serde_json::Value::Object(out)).unwrap_or_default()
}

/// Merge a theme/settings JSON into `s`. Unknown keys are ignored; returns how many settings were applied.
pub fn import_json(s: &mut Settings, text: &str) -> Result<usize, String> {
    let incoming: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("not valid JSON: {e}"))?;
    let inc = incoming.as_object().ok_or_else(|| "expected a JSON object".to_string())?;
    let mut cur = serde_json::to_value(&*s).map_err(|e| e.to_string())?;
    let obj = cur.as_object_mut().ok_or_else(|| "internal error".to_string())?;
    let mut n = 0;
    for (k, v) in inc {
        if k == "rupnow" || k == "workspace" {
            continue;
        }
        if obj.contains_key(k) {
            obj.insert(k.clone(), v.clone());
            n += 1;
        }
    }
    let new: Settings = serde_json::from_value(cur).map_err(|e| format!("a value has the wrong type: {e}"))?;
    *s = new;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_roundtrip() {
        let mut a = Settings::default();
        a.syn.insert("Keyword".into(), [1, 2, 3]);
        a.ui.insert("sidebar".into(), [9, 9, 9]);
        a.font_size = 19.0;
        a.args = "--secret".into();
        let json = export_json(&a, true);
        assert!(json.contains("Keyword") && !json.contains("--secret"));
        let mut b = Settings::default();
        let n = import_json(&mut b, &json).unwrap();
        assert!(n > 0);
        assert_eq!(b.syn.get("Keyword"), Some(&[1, 2, 3]));
        assert_eq!(b.font_size, 19.0);
        assert!(b.args.is_empty());
    }

    #[test]
    fn rejects_garbage() {
        let mut s = Settings::default();
        assert!(import_json(&mut s, "not json").is_err());
        assert!(import_json(&mut s, "{\"font_size\": \"big\"}").is_err());
        assert_eq!(s.font_size, Settings::default().font_size);
    }
}
