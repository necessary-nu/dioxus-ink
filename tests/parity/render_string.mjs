import {
    Component,
    createElement as h,
    useEffect,
    useLayoutEffect,
    useRef,
    useState,
} from 'react';
import {
    Box,
    Static,
    Text,
    measureElement,
    renderToString,
    useAnimation,
    useApp,
    useBoxMetrics,
    useCursor,
    useFocus,
    useFocusManager,
    useInput,
    useIsScreenReaderEnabled,
    usePaste,
    useStderr,
    useStdin,
    useStdout,
    useWindowSize,
} from 'ink';

class Boundary extends Component {
    constructor(props) {
        super(props);
        this.state = { caught: false };
    }
    static getDerivedStateFromError() {
        return { caught: true };
    }
    render() {
        return this.state.caught ? h(Text, null, 'caught') : this.props.children;
    }
}

export async function renderString() {
    const out = {};

    out.staticLive = renderToString(
        h(
            Box,
            { flexDirection: 'column' },
            h(Static, { items: ['a', 'b'] }, (item) => h(Text, { key: item }, item)),
            h(Text, null, 'live'),
        ),
        { columns: 20 },
    );
    out.staticOnly = renderToString(
        h(Static, { items: ['a', 'b'] }, (item) => h(Text, { key: item }, item)),
        { columns: 20 },
    );
    out.staticBlank = renderToString(
        h(
            Box,
            { flexDirection: 'column' },
            h(Static, { items: ['a'] }, (item) => h(Text, { key: item }, item)),
            h(Box, { height: 1 }),
        ),
        { columns: 20 },
    );
    function StaticGrow() {
        const [items, setItems] = useState(['s0']);
        useLayoutEffect(() => {
            setItems(['s0', 's1']);
        }, []);
        return h(
            Box,
            { flexDirection: 'column' },
            h(Static, { items }, (item, i) => h(Text, { key: item }, i + ':' + item)),
            h(Text, null, 'count=' + items.length),
        );
    }
    out.staticGrow = renderToString(h(StaticGrow), { columns: 20 });

    function StaticRemove() {
        const [show, setShow] = useState(true);
        useLayoutEffect(() => {
            setShow(false);
        }, []);
        return h(
            Box,
            { flexDirection: 'column' },
            show ? h(Static, { items: ['gone'] }, (item) => h(Text, { key: item }, item)) : null,
            h(Text, null, 'live'),
        );
    }
    out.staticRemove = renderToString(h(StaticRemove), { columns: 20 });

    function StaticReplace() {
        const [rev, setRev] = useState(0);
        useLayoutEffect(() => {
            setRev(1);
        }, []);
        return h(
            Box,
            { flexDirection: 'column' },
            h(Static, { key: rev, items: ['g' + rev] }, (item) => h(Text, { key: item }, item)),
            h(Text, null, 'gen=' + rev),
        );
    }
    out.staticReplace = renderToString(h(StaticReplace), { columns: 20 });

    let hooks = {};
    let flushPromise;
    function Hooks() {
        const app = useApp();
        const stdin = useStdin();
        const stdout = useStdout();
        const stderr = useStderr();
        const focus = useFocus({ id: 'a', autoFocus: true });
        const manager = useFocusManager();
        const win = useWindowSize();
        const reader = useIsScreenReaderEnabled();
        const anim = useAnimation({ interval: 50 });
        const cursor = useCursor();
        const ref = useRef(null);
        const reactive = useBoxMetrics(ref);
        useInput(() => {});
        usePaste(() => {});
        app.exit(7);
        flushPromise = app.waitUntilRenderFlush();
        stdout.write('NO_OUT');
        stderr.write('NO_ERR');
        let rawOk = true;
        try {
            stdin.setRawMode(true);
            stdin.setRawMode(false);
        } catch {
            rawOk = false;
        }
        manager.focus('a');
        manager.focusNext();
        manager.focusPrevious();
        manager.disableFocus();
        cursor.setCursorPosition({ x: 2, y: 1 });
        useLayoutEffect(() => {
            const m = measureElement(ref.current);
            hooks.measured = `${m.width}x${m.height}:${m.clientWidth}x${m.clientHeight}`;
        }, []);
        useEffect(() => {
            anim.reset();
        }, []);
        hooks.focus = `${focus.isFocused}:${manager.activeId ?? 'none'}`;
        hooks.stdin = `${stdin.isRawModeSupported}:${rawOk}`;
        hooks.window = `${win.columns}x${win.rows}`;
        hooks.reader = reader;
        hooks.anim = `${anim.frame}:${anim.time}:${anim.delta}`;
        hooks.metrics = reactive.hasMeasured;
        return h(Box, { ref, width: 10, height: 2 }, h(Text, null, 'hi'));
    }
    out.hooksOutput = renderToString(h(Hooks), { columns: 30 });
    await flushPromise;
    out.hooks = hooks;

    function ChainedLayout() {
        const [n, setN] = useState(0);
        useLayoutEffect(() => {
            if (n < 2) setN(n + 1);
        }, [n]);
        return h(Text, null, 'n=' + n);
    }
    out.chainedLayout = renderToString(h(ChainedLayout), { columns: 20 });

    const orderLog = [];
    function OrderChild({ name }) {
        useLayoutEffect(() => {
            orderLog.push(name + '-mount');
            return () => orderLog.push(name + '-clean');
        }, []);
        return h(Text, null, name);
    }
    function OrderParent() {
        useLayoutEffect(() => {
            orderLog.push('parent-mount');
            return () => orderLog.push('parent-clean');
        }, []);
        return h(Box, null, h(OrderChild, { name: 'a' }), h(OrderChild, { name: 'b' }));
    }
    out.orderOutput = renderToString(h(OrderParent), { columns: 20 });
    out.orderLog = orderLog;

    function EffectOnly() {
        const [val, setVal] = useState('initial');
        useEffect(() => {
            setVal('effect');
        }, []);
        return h(Text, null, val);
    }
    out.effectOnly = renderToString(h(EffectOnly), { columns: 20 });

    function NoopLayoutPlusEffect() {
        const [val, setVal] = useState('init');
        useLayoutEffect(() => {}, []);
        useEffect(() => {
            setVal('eff');
        }, []);
        return h(Text, null, val);
    }
    out.noopLayoutPlusEffect = renderToString(h(NoopLayoutPlusEffect), { columns: 20 });

    function LayoutPlusDeferred() {
        const [a, setA] = useState('init');
        const [b, setB] = useState('wait');
        useLayoutEffect(() => {
            setA('synced');
        }, []);
        useEffect(() => {
            const id = setTimeout(() => setB('late'), 0);
            Promise.resolve().then(() => setB('micro'));
            return () => clearTimeout(id);
        }, []);
        return h(Text, null, a + '/' + b);
    }
    out.layoutPlusDeferred = renderToString(h(LayoutPlusDeferred), { columns: 20 });

    const renderErrLog = [];
    function RenderSibling() {
        useLayoutEffect(() => {
            renderErrLog.push('sib-mount');
            return () => renderErrLog.push('sib-clean');
        }, []);
        return h(Text, null, 'sib');
    }
    function RenderBoom() {
        throw new Error('render boom');
    }
    try {
        renderToString(h(Box, null, h(RenderSibling), h(RenderBoom)), { columns: 20 });
        out.renderErr = 'no-error';
    } catch (error) {
        out.renderErr = error.message;
    }
    out.renderErrLog = renderErrLog;

    const layoutErrLog = [];
    function LayoutPeer({ name }) {
        useLayoutEffect(() => {
            layoutErrLog.push(name + '-mount');
            return () => layoutErrLog.push(name + '-clean');
        }, []);
        return h(Text, null, name);
    }
    function LayoutBoom() {
        useLayoutEffect(() => {
            layoutErrLog.push('boom-mount');
            throw new Error('layout boom');
        }, []);
        return h(Text, null, 'boom');
    }
    try {
        renderToString(
            h(
                Box,
                null,
                h(LayoutPeer, { name: 'first' }),
                h(LayoutBoom),
                h(LayoutPeer, { name: 'third' }),
            ),
            { columns: 20 },
        );
        out.layoutErr = 'no-error';
    } catch (error) {
        out.layoutErr = error.message;
    }
    out.layoutErrLog = layoutErrLog;

    const nestingLog = [];
    function NestingPeer() {
        useLayoutEffect(() => {
            nestingLog.push('mount');
            return () => nestingLog.push('clean');
        }, []);
        return h(Text, null, 'ok');
    }
    try {
        renderToString(h(Box, null, h(NestingPeer), 'raw'), { columns: 20 });
        out.nestingErr = 'no-error';
    } catch (error) {
        out.nestingErr = error.message;
    }
    out.nestingLog = nestingLog;

    out.boundary = renderToString(h(Boundary, null, h(RenderBoom)), { columns: 20 });

    return out;
}
