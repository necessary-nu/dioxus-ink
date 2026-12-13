use std::{collections::BTreeSet, fs, io, path::Path};

use super::CASES;

fn check_links(links: &str) -> bool {
    links.split(", ").all(|link| {
        let Some((_, target)) = link.strip_suffix(')').and_then(|s| s.split_once("](")) else {
            return false;
        };
        if let Some(case) = target.strip_prefix("cases.md#") {
            return CASES.iter().any(|&(name, _)| name == case);
        }
        target.strip_prefix("observations.md#s").is_some_and(|id| {
            id.len() == 3 && id.parse::<usize>().is_ok_and(|n| (1..=124).contains(&n))
        })
    })
}

fn check_chapter(chapter: &str, markdown: &str, expected: usize) -> io::Result<Vec<String>> {
    let mut features = BTreeSet::new();
    let mut gaps = Vec::new();
    for line in markdown.lines().filter(|s| s.starts_with("| `")) {
        let fields = line
            .trim_matches('|')
            .trim()
            .split(" | ")
            .collect::<Vec<_>>();
        let [name, _, _, status, links] = fields.as_slice() else {
            return Err(io::Error::other(format!("{chapter}: malformed row {line}")));
        };
        if !features.insert(*name) {
            return Err(io::Error::other(format!("{chapter}: duplicate {name}")));
        }
        match *status {
            "Host" if chapter == "host" => continue,
            "Mapped" if check_links(links) => continue,
            "Mapped" => gaps.push(format!("{chapter} {name} needs a comparison")),
            other => gaps.push(format!("{chapter} {name} is {}", other.trim_matches('*'))),
        }
    }
    if features.len() != expected {
        return Err(io::Error::other(format!(
            "{chapter}: expected {expected} features, found {}",
            features.len()
        )));
    }
    Ok(gaps)
}

pub fn gaps() -> io::Result<Vec<String>> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/ink-8");
    let mut gaps = Vec::new();
    for (chapter, count) in [
        ("runtime", 63),
        ("layout", 130),
        ("text", 77),
        ("input", 82),
        ("hooks", 50),
        ("access", 44),
        ("host", 37),
    ] {
        let contents = fs::read_to_string(dir.join(format!("{chapter}.md")))?;
        gaps.extend(check_chapter(chapter, &contents, count)?);
    }
    Ok(gaps)
}

#[test]
fn coverage_requires_implementation_and_live_comparisons() {
    let row =
        "| `Text` | ink | rsx | Mapped | [wrap](cases.md#wrap), [S102](observations.md#s102) |";
    assert!(check_chapter("text", row, 1).unwrap().is_empty());
    assert!(check_chapter("text", row, 2).is_err());
    assert!(check_chapter("text", &format!("{row}\n{row}"), 2).is_err());
    for gap in [
        row.replace("Mapped", "Missing"),
        row.replace("Mapped", "Partial"),
        row.replace("Mapped", "**Differs**"),
        row.replace("Mapped", "Host"),
        row.replace("#wrap", "#unknown"),
        row.replace("#s102", "#s999"),
        row.replace("[wrap](cases.md#wrap), [S102](observations.md#s102)", "—"),
    ] {
        assert_eq!(check_chapter("text", &gap, 1).unwrap().len(), 1);
    }
}
