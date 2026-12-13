use crate::{runtime::App, tree::Node};
use dioxus_core::dioxus_vdom::{
    Attribute, AttributeValue, DynamicNode, DynamicValues, Runtime, ScopeId,
    internal::TemplateRawTree as Template, view::*,
};

fn replaces_children(tag: &str, label: &str) -> bool {
    tag == "transform" || !label.is_empty()
}

impl Node {
    pub(crate) fn reader_label(&self) -> Option<&str> {
        self.string("aria_label")
            .filter(|label| replaces_children(self.tag().unwrap_or_default(), label))
    }

    pub(crate) fn skip_reader_children(&self) -> bool {
        self.flag("aria_hidden", false) || self.reader_label().is_some()
    }
}

#[doc(hidden)]
pub struct Accessible<B, C = ()>(pub B, pub C);

impl<T, A, C> Accessible<ElementBuilder<T, A, ()>, C> {
    pub fn attribute<V>(self, value: V) -> Accessible<ElementBuilder<T, (A, V), ()>, C> {
        Accessible(self.0.attribute(value), self.1)
    }

    pub fn child<V: IntoViewChild<M>, M>(
        self,
        child: V,
    ) -> Accessible<ElementBuilder<T, A, ()>, (C, V::Output)> {
        Accessible(self.0, (self.1, child.into_child()))
    }
}

impl<T: ElementTag, A: View, C: View> ViewTemplate for Accessible<ElementBuilder<T, A, ()>, C> {
    const TEMPLATE_TREE: &'static Template =
        <ElementBuilder<T, A, C> as ViewTemplate>::TEMPLATE_TREE;
}

// [spec:dtui:req:ink.access.labels]
impl<T: ElementTag, A: View, C: View> View for Accessible<ElementBuilder<T, A, ()>, C> {
    fn push(self, values: &mut DynamicValues) {
        let start = values.dynamic_attr_values().len();
        self.0.push(values);
        let reader = Runtime::try_current()
            .and_then(|rt| rt.consume_context::<App>(ScopeId::ROOT))
            .is_some_and(|app| app.screen_reader);
        if reader
            && suppressed(
                T::NAME,
                A::TEMPLATE_TREE,
                &values.dynamic_attr_values()[start..],
            )
        {
            // Keep the RSX template and its dynamic slot indices stable, but
            // never pass replaced components to Dioxus for mounting.
            placeholders(C::TEMPLATE_TREE, values);
        } else {
            self.1.push(values);
        }
    }
}

fn suppressed(tag: &str, attrs: &Template, slots: &[Box<[Attribute]>]) -> bool {
    fn matches(tag: &str, name: &str, value: &str) -> bool {
        match name {
            "aria_label" => replaces_children(tag, value),
            "aria_hidden" => value == "true",
            _ => false,
        }
    }

    fn fixed(tag: &str, attrs: &Template) -> bool {
        match attrs {
            Template::Sequence(seq) => seq.iter().any(|a| fixed(tag, a)),
            Template::StaticAttr {
                name,
                value,
                namespace: None,
            } => matches(tag, name, value),
            _ => false,
        }
    }
    fixed(tag, attrs)
        || slots.iter().flatten().any(|attr| match &attr.value {
            AttributeValue::Text(value) => matches(tag, attr.name, value),
            AttributeValue::Bool(true) => attr.name == "aria_hidden",
            _ => false,
        })
}

fn placeholders(template: &Template, values: &mut DynamicValues) {
    match template {
        Template::Sequence(views) => {
            for view in *views {
                placeholders(view, values);
            }
        }
        Template::Element {
            attrs, children, ..
        } => {
            placeholders(attrs, values);
            placeholders(children, values);
        }
        Template::DynamicNode => dynamic_node_builder(DynamicNode::default()).push(values),
        Template::DynamicAttr => dynamic_attributes_builder(Box::new([])).push(values),
        _ => {}
    }
}
