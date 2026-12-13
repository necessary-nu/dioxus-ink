use dioxus_tui::prelude::*;

static COMPLETED: GlobalSignal<usize> = Signal::global(|| 0);

#[component]
fn Status() -> Element {
    rsx! {
        column {
            text { "Build" }
            row {
                text { "Completed " }
                text { "{COMPLETED}" }
            }
        }
    }
}

fn render_status() -> (Vec<String>, Vec<dioxus_vdom::Mutation>) {
    let mut dom = VirtualDom::new(Status);
    let mut tags = Vec::new();
    for edit in dom.rebuild_to_vec().edits {
        if let dioxus_vdom::Mutation::CreateElement { tag, .. } = edit {
            tags.push(tag);
        }
    }

    dom.in_scope(ScopeId::APP, || *COMPLETED.write() = 1);
    (tags, dom.render_immediate_to_vec().edits)
}

fn main() {
    let (tags, update) = render_status();
    println!("Initial elements {tags:?}");
    println!("After updating the count\n{update:?}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use dioxus_vdom::Mutation;

    #[test]
    fn status_updates_one_existing_text_node() {
        let (tags, update) = render_status();
        assert_eq!(tags, ["column", "text", "row", "text", "text"]);
        assert!(matches!(
            update.as_slice(),
            [Mutation::PushId { .. }, Mutation::SetText { value }, Mutation::Pop]
                if value == "1"
        ));
    }
}
