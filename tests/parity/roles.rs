use dioxus_ink::prelude::*;
use std::io::{self, Write};

const ROLES: &str = include_str!("roles.txt");

// [spec:dtui:req:ink.access.roles]
fn roles() -> Element {
    let names = ROLES.lines().collect::<Vec<_>>();
    rsx! {
        column {
            for (i, &role) in names.iter().enumerate() {
                column { key: "{role}",
                    row { aria_role: role, text { "one" } text { "two" } }
                    row { aria_role: role, text { "outer" }
                        row { aria_role: role, text { "same" } }
                    }
                    row { aria_role: names[(i+1) % names.len()], text { "outer" }
                        row { aria_role: role, text { "different" } }
                    }
                    row { aria_role: role,
                        row { row { aria_role: role, text { "indirect" } } }
                    }
                }
            }
        }
    }
}

fn announce(columns: usize) -> io::Result<Vec<u8>> {
    let mut bytes = vec![];
    let options = Options {
        screen_reader: true,
        columns,
        ..Options::default()
    };
    Renderer::mount(VirtualDom::new(roles), &mut bytes, options)?.unmount()?;
    Ok(bytes)
}

pub(super) fn run() -> io::Result<()> {
    io::stdout().write_all(&announce(20)?)
}

// [spec:dtui:req:ink.access.roles/test]
#[test]
fn only_the_immediate_parent_suppresses_a_role() -> Result<(), String> {
    struct Speech {
        lines: Vec<String>,
        roles: Vec<&'static str>,
    }
    fn capture(columns: usize) -> Speech {
        let bytes = announce(columns).unwrap();
        Speech {
            lines: String::from_utf8(bytes)
                .unwrap()
                .lines()
                .map(str::to_owned)
                .collect(),
            roles: ROLES.lines().collect(),
        }
    }
    fn check(Speech { lines, roles }: Speech) -> Result<(), String> {
        if roles
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != 18
            || lines.len() != 72
        {
            return Err("expected all 18 roles in four contexts".into());
        }
        for (i, role) in roles.iter().enumerate() {
            let parent = roles[(i + 1) % roles.len()];
            let actual = &lines[4 * i..4 * i + 4];
            let expected = [
                format!("{role}: one two"),
                format!("{role}: outer same"),
                format!("{parent}: outer {role}: different"),
                format!("{role}: {role}: indirect"),
            ];
            if actual != expected {
                return Err(format!("{role} produced {actual:?}"));
            }
        }
        Ok(())
    }
    for columns in [1, 20, 80] {
        check(capture(columns))?;
    }
    Ok(())
}
