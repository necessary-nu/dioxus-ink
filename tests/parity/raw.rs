use dioxus_tui::prelude::*;
use std::{
    cell::RefCell,
    io::{self, Read, Write},
    rc::Rc,
};

#[derive(Default, Clone)]
struct Trace {
    owners: Rc<RefCell<Vec<Stdin>>>,
    events: Rc<RefCell<Vec<String>>>,
}

impl Trace {
    fn record(&self, event: impl Into<String>) {
        self.events.borrow_mut().push(event.into());
    }
}

#[component]
fn Owner() -> Element {
    let source = use_stdin();
    let trace = use_context::<Trace>();
    use_hook(|| trace.owners.borrow_mut().push(source));
    rsx! {}
}

fn app() -> Element {
    let trace = use_context::<Trace>();
    use_stdin_data(move |data| trace.record(format!("data-{}", String::from_utf8_lossy(data))));
    rsx! { Owner {} Owner {} }
}

fn exercise(kind: &str) -> io::Result<String> {
    let trace = Trace::default();
    let mut denied = kind == "denied";
    let reader = "xé".as_bytes();
    let stream = if matches!(kind, "tty" | "denied") {
        let changes = trace.clone();
        InputStream::with_raw_mode(reader, move |enabled| {
            if enabled && std::mem::take(&mut denied) {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            changes.record(if enabled { "on" } else { "off" });
            Ok(())
        })
    } else {
        InputStream::from(reader)
    };
    let dom = VirtualDom::new(app);
    dom.provide_root_context(trace.clone());
    let mut renderer =
        Renderer::mount_with_streams(dom, io::sink(), stream, io::sink(), Options::default())?;
    let mut owners = trace.owners.take();
    for owner in &owners {
        trace.record(owner.is_raw_mode_supported().to_string());
    }
    let mut first = [0];
    owners[1].read_exact(&mut first)?;
    trace.record(format!("read-{}", char::from(first[0])));
    renderer.read_input()?;
    let mut steps = if owners[0].is_raw_mode_supported() {
        vec!["a+", "b+", "a-", "b-", "a+", "a-b+", "b-", "a+"]
    } else {
        vec!["a+", "a-"]
    };
    if kind == "denied" {
        steps.insert(0, "a+");
    }
    for step in steps {
        trace.record(step);
        for &[name, sign] in step.as_bytes().as_chunks::<2>().0 {
            let input = &owners[usize::from(name == b'b')];
            if let Err(error) = input.set_raw_mode(sign == b'+') {
                match error.kind() {
                    io::ErrorKind::Unsupported => trace.record("unsupported"),
                    io::ErrorKind::PermissionDenied => trace.record("denied"),
                    _ => return Err(error),
                }
            }
        }
        renderer.render()?;
    }
    trace.record("unmount");
    renderer.unmount()?;
    Ok(trace.events.take().join(","))
}

pub(super) fn run() -> io::Result<()> {
    let snapshots = ["tty", "pipe", "missing", "denied"]
        .map(exercise)
        .into_iter()
        .collect::<io::Result<Vec<_>>>()?;
    io::stdout().write_all(snapshots.join("\0").as_bytes())
}

// [spec:dtui:req:ink.hooks.raw/test]
#[test]
fn stdin_owners_balance_requests_and_recover() -> Result<(), String> {
    struct Observations {
        tty: String,
        unsupported: [String; 2],
        retry: String,
    }

    fn observe(unsupported: [&str; 2]) -> Observations {
        Observations {
            tty: exercise("tty").unwrap(),
            unsupported: unsupported.map(|kind| exercise(kind).unwrap()),
            retry: exercise("denied").unwrap(),
        }
    }

    fn check(
        Observations {
            tty,
            unsupported,
            retry,
        }: Observations,
    ) -> Result<(), String> {
        let session =
            "true,true,data-x,read-x,data-é,a+,on,b+,a-,b-,off,a+,on,a-b+,b-,off,a+,on,unmount,off";
        if tty != session {
            return Err(format!("unbalanced raw mode requests {tty}"));
        }
        let rejected = "false,false,data-x,read-x,data-é,a+,unsupported,a-,unsupported,unmount";
        if unsupported != [rejected; 2] {
            return Err(format!(
                "unexpected pipe or missing setter behavior {unsupported:?}"
            ));
        }
        if retry != session.replacen("a+,on", "a+,denied,a+,on", 1) {
            return Err(format!("failed enable changed later transitions {retry}"));
        }
        Ok(())
    }

    check(observe(["pipe", "missing"]))
}

#[test]
fn removing_an_owner_retries_failed_restoration() -> io::Result<()> {
    fn removable() -> Element {
        let mut visible = use_signal(|| true);
        use_input(visible(), move |_| visible.set(false));
        rsx! { if visible() {Owner {}} }
    }
    let trace = Trace::default();
    let changes = trace.events.clone();
    let mut fail = true;
    let input = InputStream::with_raw_mode(io::empty(), move |enabled| {
        changes.borrow_mut().push(enabled.to_string());
        if !enabled && std::mem::take(&mut fail) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        Ok(())
    });
    let dom = VirtualDom::new(removable);
    dom.provide_root_context(trace.clone());
    let mut renderer =
        Renderer::mount_with_streams(dom, io::sink(), input, io::sink(), Options::default())?;
    let mut owner = trace.owners.take().pop().unwrap();
    owner.set_raw_mode(true)?;
    owner.set_raw_mode(true)?;
    let removed = renderer.input(Input::Key(Key::press(KeyCode::Enter)));
    assert_eq!(removed.unwrap_err().kind(), io::ErrorKind::Interrupted);
    assert_eq!(
        owner.set_raw_mode(true).unwrap_err().kind(),
        io::ErrorKind::BrokenPipe
    );
    assert_eq!(
        owner.read(&mut [0]).unwrap_err().kind(),
        io::ErrorKind::BrokenPipe
    );
    renderer.render()?;
    renderer.unmount()?;
    assert_eq!(trace.events.take(), ["true", "false", "false"]);
    Ok(())
}
