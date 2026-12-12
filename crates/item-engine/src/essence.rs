//! Reads Path of Building PoE2's generated `src/Data/Essence.lua`: one line per essence,
//! `["<id>"] = { name = "...", ..., mods = { ["<class key>"] = "<mod id>", ... }, },`.
//! Unknown keys are ignored. Any entry line that does not have this shape rejects the
//! whole file, so a format change keeps the old table instead of dropping essences.

use regex::Regex;

pub(crate) struct RawEssence {
    pub name: String,
    /// (item class key, mod id), e.g. ("Buckler", "IncreasedLife3").
    pub mods: Vec<(String, String)>,
}

pub(crate) fn parse(lua: &str) -> Result<Vec<RawEssence>, String> {
    let entry = Regex::new(r#"^\t\["[^"]+"\] = \{ (.*) \},$"#).expect("valid regex");
    let name = Regex::new(r#"\bname = "([^"]*)""#).expect("valid regex");
    let mods = Regex::new(r#"\bmods = \{ ([^}]*)\}"#).expect("valid regex");
    let pair = Regex::new(r#"\["([^"]+)"\] = "([^"]+)""#).expect("valid regex");

    let mut out = Vec::new();
    for (n, line) in lua.lines().enumerate() {
        if !line.starts_with("\t[") {
            continue;
        }
        let bad = || format!("Essence.lua line {}: unexpected shape", n + 1);
        let body = entry.captures(line).ok_or_else(bad)?.get(1).map_or("", |m| m.as_str());
        let name = name.captures(body).ok_or_else(bad)?[1].to_string();
        let mods = mods.captures(body).ok_or_else(bad)?;
        let mods = pair
            .captures_iter(&mods[1])
            .map(|p| (p[1].to_string(), p[2].to_string()))
            .collect();
        out.push(RawEssence { name, mods });
    }
    if out.is_empty() {
        return Err("Essence.lua has no essences".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = include_str!("../tests/data/pob/Essence.sample.lua");

    #[test]
    fn reads_every_entry_of_the_sample() {
        let all = parse(SAMPLE).unwrap();
        let names: Vec<&str> = all.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Lesser Essence of the Body",
                "Lesser Essence of Enhancement",
                "Lesser Essence of Electricity",
                "Lesser Essence of Abrasion",
                "Essence of the Abyss",
            ]
        );
        let body = &all[0].mods;
        assert_eq!(body.len(), 12);
        assert!(body.contains(&("Buckler".into(), "IncreasedLife3".into())));
        assert!(body.contains(&("Ring".into(), "IncreasedLife2".into())));
        assert!(all[4].mods.is_empty(), "Essence of the Abyss names no mods");
    }

    #[test]
    fn rejects_an_entry_of_another_shape() {
        let multi_line = "return {\n\t[\"Metadata/Items/Currency/X\"] = {\n\t\tname = \"X\",\n\t},\n}";
        assert!(parse(multi_line).is_err());
        let no_mods = "return {\n\t[\"Metadata/Items/Currency/X\"] = { name = \"X\", tierLevel = 1, },\n}";
        assert!(parse(no_mods).is_err());
    }

    #[test]
    fn rejects_a_file_with_no_essences() {
        assert!(parse("return {\n}").is_err());
    }
}
