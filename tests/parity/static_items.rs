use dioxus_ink::prelude::*;
use std::{
    cell::RefCell,
    io::{self, Write},
    rc::Rc,
};

const LISTS: [&str; 9] = ["AB", "ABC", "AXC", "CXA", "C", "CD", "CD", "", "E"];

#[derive(Clone, Default)]
struct Trace {
    output: Rc<RefCell<Vec<u8>>>,
    calls: Rc<RefCell<Vec<String>>>,
}

impl Write for Trace {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.output.borrow_mut().write(data)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[component]
fn List(step: usize) -> Element {
    let calls = use_context::<Trace>().calls;
    use_static_items(LISTS[step].as_bytes(), |item, index| {
        let item = char::from(*item);
        calls.borrow_mut().push(format!("{index}{item}"));
        rsx! { text { key: "{item}", "{index}{item}" } }
    })
}

fn app() -> Element {
    let mut step = use_signal(|| 0usize);
    use_input(true, move |_| step += 1);
    let key = if step() < 6 { "first" } else { "next" };
    rsx! { for group in [key] { List { key: "{group}", step: step() } } }
}

#[cfg(test)]
fn direct() -> Element {
    let mut step = use_signal(|| 0usize);
    use_input(true, move |_| step += 1);
    let key = if step() < 6 { "first" } else { "next" };
    rsx! {
        for group in [key] {
            permanent { key: "{group}",
                for (i, label) in LISTS[step()].chars().enumerate() {
                    text { key: "{label}", "{i}{label}" }
                }
            }
        }
    }
}

fn capture(app: fn() -> Element) -> io::Result<Vec<String>> {
    let trace = Trace::default();
    let dom = VirtualDom::new(app);
    dom.provide_root_context(trace.clone());
    let mut renderer = Renderer::mount(dom, trace.clone(), Options::default())?;
    let mut steps = Vec::new();
    for index in 0..LISTS.len() {
        if index > 0 {
            renderer.input(Input::Key(Key::press(KeyCode::Enter)))?;
        }
        renderer.render()?;
        let calls = trace.calls.borrow().join(",");
        let out = String::from_utf8_lossy(&trace.output.borrow()).into_owned();
        steps.push(format!("{calls}|{out}"));
    }
    renderer.unmount()?;
    Ok(steps)
}

pub(super) fn run() -> io::Result<()> {
    io::stdout().write_all(capture(app)?.join("\0").as_bytes())
}

// [spec:dtui:req:ink.text.static-items/test]
#[test]
fn committed_lengths_control_callbacks_and_output() -> Result<(), String> {
    struct Snapshots {
        steps: io::Result<Vec<String>>,
        callbacks: bool,
    }
    fn replay(component: fn() -> Element, callbacks: bool) -> Snapshots {
        Snapshots {
            steps: capture(component),
            callbacks,
        }
    }
    fn check(Snapshots { steps, callbacks }: Snapshots) -> Result<(), String> {
        let steps = steps.map_err(|e| e.to_string())?;
        let mut history = Vec::new();
        let additions = ["0A,1B", "2C", "", "", "", "1D", "0C,1D", "", "0E"];
        for (i, batch) in additions.into_iter().enumerate() {
            history.extend(batch.split(',').filter(|s| !s.is_empty()));
            let calls = if callbacks {
                history.join(",")
            } else {
                String::new()
            };
            let expected = format!("{calls}|{}\n", history.join("\n"));
            if steps[i] != expected {
                return Err(format!(
                    "step {i} expected {expected:?}, saw {:?}",
                    steps[i]
                ));
            }
        }
        Ok(())
    }
    check(replay(app, true))?;
    check(replay(direct, false))
}
