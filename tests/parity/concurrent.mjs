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

async function runMode(concurrent) {
    const stdin = Object.assign(new PassThrough(), {isTTY: true, setRawMode() {}});
    const stdout = Object.assign(new PassThrough(), {isTTY: true, columns: 60, rows: 10});
    const frames = [];
    stdout.on('data', data => frames.push(String(data).replace(/\n/g, '|')));

    const transGate = Promise.withResolvers();
    const detailGate = Promise.withResolvers();
    let detailReady = false;

    function AsyncDetail({show}) {
        if (show && !detailReady) {
            throw detailGate.promise;
        }
        return h(Text, null, show ? 'detail:ready' : 'detail:off');
    }

    function Panel() {
        const [typed, setTyped] = useState('');
        const [tab, setTab] = useState('home');
        const [showDetail, setShowDetail] = useState(false);
        const [isPending, startTransition] = useTransition();
        const deferred = useDeferredValue(typed);
        const label = useDeferredValue('live', 'init');
        useInput(ch => {
            if (ch === 'T') {
                startTransition(async () => {
                    await transGate.promise;
                    startTransition(() => setTab('reports'));
                });
            } else if (ch === '1') {
                setTyped(s => s + '1');
                startTransition(() => setTab('summary'));
            } else if (ch === 'S') {
                setShowDetail(true);
            } else {
                setTyped(s => s + ch);
            }
        });
        return h(
            Box,
            {flexDirection: 'column'},
            h(Text, null, `in=${typed} def=${deferred} lbl=${label} pend=${isPending} tab=${tab}`),
            h(Suspense, {fallback: h(Text, null, 'detail:loading')}, h(AsyncDetail, {show: showDetail})),
        );
    }

    const mode = concurrent ? 'concurrent' : 'sync';
    const lines = [];
    const record = stage => lines.push(`${mode} ${stage}: ${frames.splice(0).join(' -> ')}`);

    const app = render(h(Panel), {
        stdin,
        stdout,
        debug: true,
        interactive: true,
        patchConsole: false,
        kittyKeyboard: {mode: 'disabled'},
        concurrent,
    });
    try {
        record('immediate');
        await app.waitUntilRenderFlush();
        await waitFor(() => frames.some(frame => frame.includes('lbl=live')));
        record('mount');

        stdin.write('T');
        await waitFor(() => frames.some(frame => frame.includes('pend=true')));
        await delay(10);
        record('transition-start');

        stdin.write('a');
        await waitFor(() => frames.some(frame => frame.includes('def=a')));
        await delay(10);
        record('urgent-during-transition');

        transGate.resolve();
        await waitFor(() =>
            frames.some(frame => frame.includes('tab=reports') && frame.includes('pend=false')),
        );
        await delay(10);
        record('transition-resolve');

        stdin.write('1');
        await waitFor(() =>
            frames.some(frame => frame.includes('tab=summary') && frame.includes('pend=false')),
        );
        await delay(10);
        record('mixed-update');

        stdin.write('S');
        await waitFor(() => frames.some(frame => frame.includes('detail:loading')));
        await delay(10);
        record('suspense-fallback');

        stdin.write('b');
        await waitFor(() => frames.some(frame => frame.includes('def=a1b')));
        await delay(10);
        record('urgent-during-suspense');

        detailReady = true;
        detailGate.resolve();
        await waitFor(() => frames.some(frame => frame.includes('detail:ready')));
        await delay(10);
        record('suspense-resolve');
    } finally {
        app.unmount();
    }
    await app.waitUntilExit();
    return lines;
}

export async function concurrent() {
    const lines = [];
    for (const enabled of [false, true]) {
        lines.push(...await runMode(enabled));
    }
    return lines.join('\n') + '\n';
}
