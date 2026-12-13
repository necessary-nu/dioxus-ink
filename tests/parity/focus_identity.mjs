import {PassThrough} from 'node:stream';
import {Fragment, createElement as h, useState} from 'react';
import {useFocus, useFocusManager} from 'ink';

const delay = ms => new Promise(resolve => setTimeout(resolve, ms));

const EXPLICIT = new Set(['exp', 'dup', 'idle', 'alt', 'p', 'c']);

function makeNormalizer() {
    const generated = new Map();
    return id => {
        if (id === undefined) return '-';
        if (EXPLICIT.has(id)) return id;
        if (!generated.has(id)) {
            generated.set(id, 'gen' + generated.size);
        }
        return generated.get(id);
    };
}

async function runMain(observe, supported) {
    const raw = [];
    const stdin = Object.assign(new PassThrough(), {
        isTTY: supported,
        setRawMode(enabled) {
            raw.push(enabled ? 'on' : 'off');
        },
    });
    const norm = makeNormalizer();
    let setItems;
    let manager;
    let handles = {};

    function Target({name, id, isActive = true, autoFocus = false}) {
        const result = useFocus({id, isActive, autoFocus});
        handles[name] = result;
        return null;
    }

    function App() {
        const [items, update] = useState([
            {key: 'g1', name: 'g1', id: undefined, isActive: true, autoFocus: true},
            {key: 'exp', name: 'exp', id: 'exp', isActive: true, autoFocus: false},
            {key: 'd1', name: 'd1', id: 'dup', isActive: true, autoFocus: false},
            {key: 'idle', name: 'idle', id: 'idle', isActive: false, autoFocus: true},
            {key: 'd2', name: 'd2', id: 'dup', isActive: true, autoFocus: false},
        ]);
        setItems = update;
        manager = useFocusManager();
        handles = {};
        return h(
            Fragment,
            null,
            ...items.map(item =>
                h(Target, {
                    key: item.key,
                    name: item.name,
                    id: item.id,
                    isActive: item.isActive,
                    autoFocus: item.autoFocus,
                }),
            ),
        );
    }

    const trace = [];
    const snap = (label, names) => {
        const flags = names.map(name => `${name}=${Number(handles[name]?.isFocused ?? false)}`).join(',');
        trace.push(`${label}:${norm(manager.activeId)}[${flags}]`);
    };
    const stepNext = async () => {
        if (supported) stdin.write('\t');
        else manager.focusNext();
        await delay(10);
    };
    const stepPrev = async () => {
        if (supported) stdin.write('\x1b[Z');
        else manager.focusPrevious();
        await delay(10);
    };
    const apply = async next => {
        setItems(next);
        await delay(10);
    };

    await observe(h(App), {stdin}, async () => {
        await delay(10);
        const all = ['g1', 'exp', 'd1', 'idle', 'd2'];
        const gen0Raw = manager.activeId;
        snap('init', all);

        await stepNext();
        snap('t1', all);
        await stepNext();
        snap('t2', all);
        await stepNext();
        snap('t3', all);
        await stepPrev();
        snap('p1', all);

        handles.d1.focus('exp');
        await delay(10);
        snap('f-exp', all);
        handles.exp.focus(gen0Raw);
        await delay(10);
        snap('f-gen0', all);
        handles.g1.focus('missing');
        await delay(10);
        snap('f-miss', all);
        handles.g1.focus('idle');
        await delay(10);
        snap('f-idle', all);

        await apply([
            {key: 'd2', name: 'd2', id: 'dup', isActive: true, autoFocus: false},
            {key: 'idle', name: 'idle', id: 'idle', isActive: false, autoFocus: true},
            {key: 'd1', name: 'd1', id: 'dup', isActive: true, autoFocus: false},
            {key: 'exp', name: 'exp', id: 'exp', isActive: true, autoFocus: false},
            {key: 'g1', name: 'g1', id: undefined, isActive: true, autoFocus: true},
        ]);
        snap('reord', all);
        await stepNext();
        snap('ro1', all);
        await stepNext();
        snap('ro2', all);
        await stepNext();
        snap('ro3', all);

        await apply([
            {key: 'd2', name: 'd2', id: 'dup', isActive: true, autoFocus: false},
            {key: 'idle', name: 'idle', id: 'idle', isActive: false, autoFocus: true},
            {key: 'd1', name: 'd1', id: 'dup', isActive: true, autoFocus: false},
            {key: 'exp', name: 'exp', id: 'exp', isActive: true, autoFocus: false},
            {key: 'g1', name: 'g1', id: undefined, isActive: false, autoFocus: true},
        ]);
        snap('deact-g1', all);
        await apply([
            {key: 'd2', name: 'd2', id: 'dup', isActive: true, autoFocus: false},
            {key: 'idle', name: 'idle', id: 'idle', isActive: true, autoFocus: true},
            {key: 'd1', name: 'd1', id: 'dup', isActive: true, autoFocus: false},
            {key: 'exp', name: 'exp', id: 'exp', isActive: true, autoFocus: false},
            {key: 'g1', name: 'g1', id: undefined, isActive: false, autoFocus: true},
        ]);
        snap('react-idle', all);
        for (let i = 1; i <= 4; i++) {
            await stepNext();
            snap('ri' + i, all);
        }

        await apply([
            {key: 'd2', name: 'd2', id: 'dup', isActive: true, autoFocus: false},
            {key: 'idle', name: 'idle', id: 'idle', isActive: true, autoFocus: true},
            {key: 'd1', name: 'd1', id: 'dup', isActive: true, autoFocus: false},
            {key: 'exp', name: 'exp', id: 'exp', isActive: true, autoFocus: false},
            {key: 'g1', name: 'g1', id: undefined, isActive: true, autoFocus: true},
        ]);
        snap('react-g1', all);
        await stepPrev();
        snap('rg-prev', all);

        await apply([
            {key: 'd2', name: 'd2', id: 'dup', isActive: true, autoFocus: false},
            {key: 'idle', name: 'idle', id: 'idle', isActive: true, autoFocus: true},
            {key: 'd1', name: 'd1', id: 'dup', isActive: true, autoFocus: false},
            {key: 'exp', name: 'exp', id: 'exp', isActive: true, autoFocus: false},
            {key: 'g1', name: 'g1', id: undefined, isActive: true, autoFocus: false},
        ]);
        snap('auto-off', all);
        for (let i = 1; i <= 4; i++) {
            await stepNext();
            snap('ao' + i, all);
        }

        await apply([
            {key: 'd2', name: 'd2', id: 'dup', isActive: true, autoFocus: false},
            {key: 'idle', name: 'idle', id: 'idle', isActive: true, autoFocus: true},
            {key: 'd1', name: 'd1', id: 'dup', isActive: true, autoFocus: false},
            {key: 'exp', name: 'exp', id: 'exp', isActive: true, autoFocus: false},
            {key: 'g1', name: 'g1', id: 'alt', isActive: true, autoFocus: true},
        ]);
        snap('id-alt', all);
        await apply([
            {key: 'd2', name: 'd2', id: 'dup', isActive: true, autoFocus: false},
            {key: 'idle', name: 'idle', id: 'idle', isActive: true, autoFocus: true},
            {key: 'd1', name: 'd1', id: 'dup', isActive: true, autoFocus: false},
            {key: 'exp', name: 'exp', id: 'exp', isActive: true, autoFocus: false},
            {key: 'g1', name: 'g1', id: undefined, isActive: true, autoFocus: true},
        ]);
        snap('id-gen0', all);

        const noG1 = ['exp', 'd1', 'idle', 'd2'];
        await apply([
            {key: 'd2', name: 'd2', id: 'dup', isActive: true, autoFocus: false},
            {key: 'idle', name: 'idle', id: 'idle', isActive: true, autoFocus: true},
            {key: 'd1', name: 'd1', id: 'dup', isActive: true, autoFocus: false},
            {key: 'exp', name: 'exp', id: 'exp', isActive: true, autoFocus: false},
        ]);
        snap('rm-g1', noG1);

        handles.d1.focus('exp');
        await delay(10);
        snap('pre-rep', noG1);
        await apply([
            {key: 'd2', name: 'd2', id: 'dup', isActive: true, autoFocus: false},
            {key: 'idle', name: 'idle', id: 'idle', isActive: true, autoFocus: true},
            {key: 'd1', name: 'd1', id: 'dup', isActive: true, autoFocus: false},
            {key: 'exp2', name: 'exp', id: 'exp', isActive: true, autoFocus: false},
        ]);
        snap('rep-noauto', noG1);
        for (let i = 1; i <= 3; i++) {
            await stepNext();
            snap('rn' + i, noG1);
        }

        await apply([
            {key: 'd2', name: 'd2', id: 'dup', isActive: true, autoFocus: false},
            {key: 'idle', name: 'idle', id: 'idle', isActive: true, autoFocus: true},
            {key: 'd1', name: 'd1', id: 'dup', isActive: true, autoFocus: false},
            {key: 'exp3', name: 'exp', id: 'exp', isActive: true, autoFocus: true},
        ]);
        snap('rep-auto', noG1);

        await apply([
            {key: 'exp3', name: 'exp', id: 'exp', isActive: false, autoFocus: false},
        ]);
        snap('all-off', ['exp']);
        trace.push('raw0:' + raw.join(','));

        await apply([
            {key: 's1', name: 'sole', id: undefined, isActive: true, autoFocus: true},
        ]);
        snap('sole1', ['sole']);
        trace.push('raw1:' + raw.join(','));
        await apply([
            {key: 's2', name: 'sole', id: undefined, isActive: true, autoFocus: true},
        ]);
        snap('sole2', ['sole']);
        trace.push('raw2:' + raw.join(','));
    });
    trace.push('raw-end:' + raw.join(','));
    return trace.join('|');
}

async function runParentChild(observe) {
    const raw = [];
    const stdin = Object.assign(new PassThrough(), {
        isTTY: true,
        setRawMode(enabled) {
            raw.push(enabled ? 'on' : 'off');
        },
    });
    let setShow;
    let manager;
    let handles = {};

    function Child({autoFocus}) {
        handles.c = useFocus({id: 'c', autoFocus});
        return null;
    }

    function Parent() {
        const [state, update] = useState({show: true, childAuto: true});
        setShow = update;
        manager = useFocusManager();
        handles = {};
        handles.p = useFocus({id: 'p', autoFocus: true});
        return state.show ? h(Child, {autoFocus: state.childAuto}) : null;
    }

    const trace = [];
    const snap = label => {
        trace.push(
            `${label}:${manager.activeId ?? '-'}[p=${Number(handles.p?.isFocused ?? false)},c=${Number(handles.c?.isFocused ?? false)}]`,
        );
    };

    await observe(h(Parent), {stdin}, async () => {
        await delay(10);
        snap('init');
        stdin.write('\t');
        await delay(10);
        snap('t1');
        stdin.write('\t');
        await delay(10);
        snap('t2');
        setShow({show: false, childAuto: false});
        await delay(10);
        snap('hide');
        setShow({show: true, childAuto: false});
        await delay(10);
        snap('remount');
        stdin.write('\t');
        await delay(10);
        snap('rt1');
        stdin.write('\t');
        await delay(10);
        snap('rt2');
    });
    trace.push('raw:' + raw.join(','));
    return trace.join('|');
}

export async function focusIdentity(observe) {
    return [
        await runMain(observe, true),
        await runMain(observe, false),
        await runParentChild(observe),
    ].join('\0');
}
