//! Reads Path of Building PoE2's generated `src/Data/Essence.lua`: one line per essence,
//! `["<id>"] = { name = "...", ..., mods = { ["<class key>"] = "<mod id>", ... }, },`.
//! Unknown keys are ignored. Any entry line that does not have this shape rejects the
//! whole file, so a format change keeps the old table instead of dropping essences.

use crate::table::EssenceKind;
use regex::Regex;

pub(crate) struct RawEssence {
    pub name: String,
    /// From the id; `None` for an id of no known kind, which the converter leaves out.
    pub kind: Option<EssenceKind>,
    /// (item class key, mod id), e.g. ("Buckler", "IncreasedLife3").
    pub mods: Vec<(String, String)>,
}

pub(crate) fn parse(lua: &str) -> Result<Vec<RawEssence>, String> {
    let entry = Regex::new(r#"^\t\["([^"]+)"\] = \{ (.*) \},$"#).expect("valid regex");
    let name = Regex::new(r#"\bname = "([^"]*)""#).expect("valid regex");
    let mods = Regex::new(r#"\bmods = \{ ([^}]*)\}"#).expect("valid regex");
    let pair = Regex::new(r#"\["([^"]+)"\] = "([^"]+)""#).expect("valid regex");

    let mut out = Vec::new();
    for (n, line) in lua.lines().enumerate() {
        if !line.starts_with("\t[") {
            continue;
        }
        let bad = || format!("Essence.lua line {}: unexpected shape", n + 1);
        let entry = entry.captures(line).ok_or_else(bad)?;
        let kind = kind(&entry[1]);
        let body = entry.get(2).map_or("", |m| m.as_str());
        let name = name.captures(body).ok_or_else(bad)?[1].to_string();
        let mods = mods.captures(body).ok_or_else(bad)?;
        let mods = pair
            .captures_iter(&mods[1])
            .map(|p| (p[1].to_string(), p[2].to_string()))
            .collect();
        out.push(RawEssence { name, kind, mods });
    }
    if out.is_empty() {
        return Err("Essence.lua has no essences".into());
    }
    Ok(out)
}

/// The kind an id names by its last segment: `CurrencyLesserEssenceLife` is lesser,
/// `CurrencyEssenceLife` normal.
fn kind(id: &str) -> Option<EssenceKind> {
    let name = id.rsplit('/').next()?.strip_prefix("Currency")?;
    [
        ("LesserEssence", EssenceKind::Lesser),
        ("GreaterEssence", EssenceKind::Greater),
        ("PerfectEssence", EssenceKind::Perfect),
        ("CorruptedEssence", EssenceKind::Corrupted),
        ("Essence", EssenceKind::Normal),
    ]
    .into_iter()
    .find_map(|(prefix, kind)| name.starts_with(prefix).then_some(kind))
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
                "Essence of Ruin",
                "Essence of Hysteria",
                "Essence of the Abyss",
            ]
        );
        let body = &all[0].mods;
        assert_eq!(body.len(), 12);
        assert!(body.contains(&("Buckler".into(), "IncreasedLife3".into())));
        assert!(body.contains(&("Ring".into(), "IncreasedLife2".into())));
        assert!(all[6].mods.is_empty(), "Essence of the Abyss names no mods");
        assert_eq!(all[0].kind, Some(EssenceKind::Lesser));
        assert_eq!(all[6].kind, Some(EssenceKind::Corrupted));
    }

    #[test]
    fn kind_comes_from_the_id() {
        let kinds = [
            "Metadata/Items/Currency/CurrencyLesserEssenceLife",
            "Metadata/Items/Currency/CurrencyEssenceLife",
            "Metadata/Items/Currency/CurrencyGreaterEssenceLife",
            "Metadata/Items/Currency/CurrencyPerfectEssenceLife",
            "Metadata/Items/Currency/CurrencyCorruptedEssenceHysteria",
            "Metadata/Items/Currency/CurrencyNewEssenceLife",
            "Metadata/Items/Currency/SomethingElse",
        ]
        .map(kind);
        use EssenceKind::*;
        let expected = [Some(Lesser), Some(Normal), Some(Greater), Some(Perfect), Some(Corrupted), None, None];
        assert_eq!(kinds, expected);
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
