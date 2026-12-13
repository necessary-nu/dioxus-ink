import {PassThrough} from 'node:stream';
import {setTimeout as delay} from 'node:timers/promises';
import {
    createElement as h,
    Suspense,
    useDeferredValue,
    useState,
    useTransition,
} from 'react';
import {Box, render, Text, useInput} from 'ink';

async function waitFor(predicate) {
    for (let i = 0; i < 100 && !predicate(); i++) {
        await delay(10);
    }
}

function keyLabel(input, key) {
    return key.upArrow ? 'UP' : input;
}

async function runMode(concurrent) {
    const stdin = Object.assign(new PassThrough(), {isTTY: true, setRawMode() {}});
    const stdout = Object.assign(new PassThrough(), {isTTY: true, columns: 60, rows: 10});
    const events = [];
    stdout.on('data', data => events.push('echo:' + String(data).replace(/\n/g, '|')));

    const suspGate = Promise.withResolvers();
    const transGate = Promise.withResolvers();
    let suspReady = false;

    function SuspendedPane({active}) {
        if (active && !suspReady) {
            throw suspGate.promise;
        }
        return h(Text, null, active ? 'pane:ready' : 'pane:idle');
    }

    function ChildListener() {
        useInput((ch, key) => {
            events.push('cb:child:' + keyLabel(ch, key));
        });
        return null;
    }

    let triggerDeferredWithKey;

    function Scene() {
        const [typed, setTyped] = useState('');
        const [tab, setTab] = useState('home');
        const [showPane, setShowPane] = useState(false);
        const [isPending, startTransition] = useTransition();
        const deferred = useDeferredValue(typed);

        triggerDeferredWithKey = () => {
            startTransition(() => {
                setTab('deferred');
                stdin.write('z');
            });
        };

        useInput((ch, key) => {
            const label = keyLabel(ch, key);
            events.push('cb:parent:' + label);
            if (label === 'S') {
                setShowPane(true);
            } else if (label === 'T') {
                startTransition(async () => {
                    await transGate.promise;
                    startTransition(() => setTab('reports'));
                });
            } else if (label === 'M') {
                setTyped(s => s + 'm');
                startTransition(() => setTab('summary'));
            } else {
                setTyped(s => s + label);
            }
        });

        return h(
            Box,
            {flexDirection: 'column'},
            h(ChildListener),
            h(Text, null, `in=${typed} def=${deferred} pend=${isPending} tab=${tab}`),
            h(Suspense, {fallback: h(Text, null, 'pane:loading')}, h(SuspendedPane, {active: showPane})),
        );
    }

    const mode = concurrent ? 'concurrent' : 'sync';
    const lines = [];
    const record = stage => lines.push(`${mode} ${stage}: ${events.splice(0).join(' -> ')}`);

    const app = render(h(Scene), {
        stdin,
        stdout,
        debug: true,
        interactive: true,
        patchConsole: false,
        kittyKeyboard: {mode: 'disabled'},
        concurrent,
        onRender() {
            events.push('render');
        },
    });
    try {
        await app.waitUntilRenderFlush();
        await waitFor(() => events.some(entry => entry.includes('pane:idle')));
        await delay(10);
        record('mount');

        stdin.write('S');
        await waitFor(() => events.some(entry => entry.includes('pane:loading')));
        await delay(10);
        record('suspend');

        stdin.write('a');
        await waitFor(() => events.some(entry => entry.includes('def=a')));
        await delay(10);
        record('key-while-suspended');

        stdin.write('b\x1b[Ac');
        await waitFor(() => events.some(entry => entry.includes('def=abUPc')));
        await delay(10);
        record('multi-event-chunk');

        stdin.write('T');
        await waitFor(() => events.some(entry => entry.includes('pend=true')));
        await delay(10);
        record('transition-start');

        stdin.write('d');
        await waitFor(() => events.some(entry => entry.includes('def=abUPcd')));
        await delay(10);
        record('key-during-transition');

        transGate.resolve();
        await waitFor(() =>
            events.some(entry => entry.includes('tab=reports') && entry.includes('pend=false')),
        );
        await delay(10);
        record('transition-resolve');

        stdin.write('M');
        await waitFor(() =>
            events.some(entry => entry.includes('tab=summary') && entry.includes('pend=false')),
        );
        await delay(10);
        record('mixed-key-and-transition');

        triggerDeferredWithKey();
        await waitFor(() =>
            events.some(entry => entry.includes('tab=deferred') && entry.includes('def=abUPcdmz')),
        );
        await delay(10);
        record('key-during-deferred-transition');

        suspReady = true;
        suspGate.resolve();
        await waitFor(() => events.some(entry => entry.includes('pane:ready')));
        await delay(10);
        record('suspense-resolve');
    } finally {
        app.unmount();
    }
    await app.waitUntilExit();
    return lines;
}

export async function inputPriority() {
    const lines = [];
    for (const enabled of [false, true]) {
        lines.push(...await runMode(enabled));
    }
    return lines.join('\n') + '\n';
}
