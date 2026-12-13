import {readFileSync} from 'node:fs';
import {createElement as h, useLayoutEffect} from 'react';
import {Box, Text, useAnimation} from 'ink';

const steps = readFileSync(new URL('./scheduler.txt', import.meta.url), 'utf8').trim().split(/\s+/);

async function replay(observe, advance, deadlines, maxFps, debug) {
    const samples = new Map();
    const results = [];
    let redraws = 0;
    function Meter({interval}) {
        const {frame, time, delta} = useAnimation({interval});
        const line = [interval, frame, time, delta].join(':');
        useLayoutEffect(() => {
            samples.set(interval, line);
            return () => samples.delete(interval);
        }, [interval, line]);
        return h(Text, null, line);
    }
    const panel = () => h(Box, {flexDirection: 'column'},
        ...intervals.map(interval => h(Meter, {interval, key: interval})),
        h(Text, null, 'end'));
    const intervals = [20, 30];
    const options = {maxFps, debug, onRender: () => redraws++};
    await observe(panel(), options, async (_, app) => {
        for (const step of steps) {
            if (step.startsWith('remove-')) {
                intervals.shift();
                app.rerender(panel());
            } else {
                advance(Number(step));
            }
            await new Promise(setImmediate);
            await new Promise(setImmediate);
            const lines = [...intervals.map(ms => samples.get(ms)), 'end'];
            const due = debug ? deadlines().join(',') : '';
            results.push([maxFps, step, redraws, due, ...lines].join(' '));
        }
    });
    return results;
}

export async function scheduler(observe, controlledClock) {
    const output = [];
    for (const [fps, debug] of [[20, false], [40, false], [20, true]]) {
        const rows = await controlledClock((advance, deadlines) =>
            replay(observe, advance, deadlines, fps, debug));
        output.push(...rows);
    }
    return output.join('\n') + '\n';
}
