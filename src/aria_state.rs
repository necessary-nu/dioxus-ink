use dioxus_core::dioxus_vdom::{AttributeValue, IntoAttributeValue};

/// Ordered screen-reader states for `aria_state`. Reassigning a field changes
/// its value without changing the order in which the fields were supplied.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[must_use]
pub struct AriaState(Vec<(&'static str, bool)>);

macro_rules! states {
    ($($name:ident),+) => {
        impl AriaState {
            $(
                pub fn $name(mut self, enabled: bool) -> Self {
                    self.set(stringify!($name), enabled);
                    self
                }
            )+
        }
    };
}

states!(
    busy,
    checked,
    disabled,
    expanded,
    multiline,
    multiselectable,
    readonly,
    required,
    selected
);

impl AriaState {
    fn set(&mut self, field: &'static str, enabled: bool) {
        if let Some((_, value)) = self.0.iter_mut().find(|(name, _)| *name == field) {
            *value = enabled;
        } else {
            self.0.push((field, enabled));
        }
    }
}

impl IntoAttributeValue for AriaState {
    // [spec:dtui:req:ink.access.states]
    fn into_value(self) -> AttributeValue {
        let names = self
            .0
            .into_iter()
            .filter_map(|(name, active)| active.then_some(name))
            .collect::<Vec<_>>();
        if names.is_empty() {
            AttributeValue::None
        } else {
            AttributeValue::Text(names.join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // [spec:dtui:req:ink.access.states/test]
    #[test]
    fn updating_fields_preserves_their_original_positions() -> Result<(), String> {
        struct Attribute {
            value: AttributeValue,
            names: Option<&'static str>,
        }
        fn convert(state: AriaState, names: Option<&'static str>) -> Attribute {
            Attribute {
                value: state.into_value(),
                names,
            }
        }
        fn check(Attribute { value, names }: Attribute) -> Result<(), String> {
            match (value, names) {
                (AttributeValue::Text(s), Some(expected)) if s == expected => Ok(()),
                (AttributeValue::None, None) => Ok(()),
                (actual, expected) => Err(format!("{actual:?} should represent {expected:?}")),
            }
        }
        let state = AriaState::default().required(false).busy(true);
        check(convert(state.clone(), Some("busy")))?;
        check(convert(
            state.clone().required(true),
            Some("required, busy"),
        ))?;
        check(convert(state.busy(false), None))
    }
}
