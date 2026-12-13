import {PassThrough} from 'node:stream';
import {Fragment, createElement as h, useState} from 'react';
import {useFocus, useInput} from 'ink';

const delay = ms => new Promise(resolve => setTimeout(resolve, ms));

async function runNested(observe) {
    const raw = [];
    const stdin = Object.assign(new PassThrough(), {
        isTTY: true,
        setRawMode(enabled) {
            raw.push(enabled ? 'on' : 'off');
        },
    });
    const received = [];
    let setConfig;

    function Leaf({name, active, version, useDefault = false}) {
        const handler = input => {
            received.push(`${name}@${version}:${input}`);
        };
        if (useDefault) {
            useInput(handler);
        } else {
            useInput(handler, {isActive: active});
        }
        return null;
    }

    function Branch({name, active, version, child}) {
        useInput(
            input => {
                received.push(`${name}@${version}:${input}`);
            },
            {isActive: active},
        );
        return child ?? null;
    }

    function App() {
        const [config, update] = useState({
            r1: true,
            r1Default: true,
            r2: true,
            rVer: 1,
            a: true,
            la: true,
            aVer: 1,
            b: false,
            lb: false,
            showLate: false,
            showSwap: false,
            swapKey: 's1',
            extraFocus: false,
        });
        setConfig = update;
        const r1Handler = input => {
            received.push(`R1@${config.rVer}:${input}`);
        };
        if (config.r1Default) {
            useInput(r1Handler);
        } else {
            useInput(r1Handler, {isActive: config.r1});
        }
        useInput(
            input => {
                received.push(`R2:${input}`);
            },
            {isActive: config.r2},
        );
        useFocus({id: 'f', isActive: config.extraFocus});
        return h(
            Fragment,
            null,
            h(Branch, {
                name: 'A',
                active: config.a,
                version: config.aVer,
                child: h(Leaf, {name: 'LA', active: config.la, version: config.aVer}),
            }),
            h(Branch, {
                name: 'B',
                active: config.b,
                version: 1,
                child: h(Leaf, {name: 'LB', active: config.lb, version: 1}),
            }),
            config.showLate ? h(Leaf, {name: 'LATE', active: true, version: 1}) : null,
            config.showSwap
                ? h(Leaf, {key: config.swapKey, name: config.swapKey, active: true, version: 1})
                : null,
        );
    }

    const trace = [];
    await observe(h(App), {stdin}, async () => {
        const apply = async patch => {
            setConfig(prev => ({...prev, ...patch}));
            await delay(10);
        };
        const send = async (label, ch) => {
            received.length = 0;
            stdin.write(ch);
            await delay(10);
            trace.push(`${label}:${received.join(',')}[${raw.join(',')}]`);
        };
        const mark = label => {
            trace.push(`${label}:-[${raw.join(',')}]`);
        };

        await send('init', '1');

        await apply({rVer: 2, aVer: 2});
        await send('replace', '2');

        await apply({b: true, lb: true});
        await send('sub-on', '3');

        await apply({la: false});
        await send('la-off', '4');

        await apply({la: true});
        await send('la-on', '5');

        await apply({showLate: true});
        await send('late', '6');

        await apply({
            r1Default: false,
            r1: false,
            r2: false,
            a: false,
            la: false,
            b: false,
            lb: false,
            showLate: false,
        });
        mark('all-off');

        await apply({r1: true, a: true, la: true});
        await send('re-nest', '7');

        await apply({r1: false, a: false, la: false, showSwap: true, swapKey: 's1'});
        await send('swap1', '8');

        await apply({swapKey: 's2'});
        await send('swap2', '9');

        await apply({showSwap: false});
        mark('rm-last');

        await apply({extraFocus: true, r1: true});
        await send('shared-on', 'a');

        await apply({r1: false});
        await send('focus-holds', 'b');

        await apply({extraFocus: false});
        mark('focus-off');

        await apply({r1: true});
        mark('pre-unmount');
    });
    trace.push(`end:[${raw.join(',')}]`);
    return trace.join('|');
}

async function runKeyedAndSnapshot(observe) {
    const raw = [];
    const stdin = Object.assign(new PassThrough(), {
        isTTY: true,
        setRawMode(enabled) {
            raw.push(enabled ? 'on' : 'off');
        },
    });
    const received = [];
    let setState;

    function Item({name, active, onBang}) {
        useInput(
            input => {
                received.push(`${name}:${input}`);
                if (input === '!' && onBang) {
                    onBang();
                }
            },
            {isActive: active},
        );
        return null;
    }

    function App() {
        const [state, update] = useState({
            order: ['k1', 'k2'],
            active: {k1: false, k2: false},
        });
        setState = update;
        return h(
            Fragment,
            null,
            ...state.order.map(name =>
                h(Item, {
                    key: name,
                    name,
                    active: state.active[name],
                    onBang:
                        name === 'k1'
                            ? () =>
                                  update(prev => ({
                                      ...prev,
                                      active: {...prev.active, k2: false},
                                  }))
                            : undefined,
                }),
            ),
        );
    }

    const trace = [];
    await observe(h(App), {stdin}, async () => {
        trace.push(`mount:[${raw.join(',')}]`);

        setState({order: ['k1', 'k2'], active: {k1: true, k2: true}});
        await delay(10);
        received.length = 0;
        stdin.write('x');
        await delay(10);
        trace.push(`both:${received.join(',')}[${raw.join(',')}]`);

        setState({order: ['k2', 'k1'], active: {k1: true, k2: true}});
        await delay(10);
        received.length = 0;
        stdin.write('y');
        await delay(10);
        trace.push(`reorder:${received.join(',')}[${raw.join(',')}]`);

        received.length = 0;
        stdin.write('!');
        await delay(10);
        trace.push(`bang:${received.join(',')}[${raw.join(',')}]`);

        received.length = 0;
        stdin.write('?');
        await delay(10);
        trace.push(`after:${received.join(',')}[${raw.join(',')}]`);
    });
    trace.push(`end:[${raw.join(',')}]`);
    return trace.join('|');
}

export async function inputListeners(observe) {
    return [await runNested(observe), await runKeyedAndSnapshot(observe)].join('\n') + '\n';
}
