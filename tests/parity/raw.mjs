import {PassThrough} from 'node:stream';
import {once} from 'node:events';
import {Fragment, createElement as h} from 'react';
import {useStdin} from 'ink';

async function exercise(observe, kind) {
    const trace = [];
    let denied = kind === 'denied';
    const stdin = Object.assign(new PassThrough(), {isTTY: kind !== 'pipe'});
    if (kind !== 'missing') {
        stdin.setRawMode = enabled => {
            if (enabled && denied) {
                denied = false;
                throw Error('denied');
            }
            trace.push(enabled ? 'on' : 'off');
        };
    }
    const owners = {};
    function Owner({name}) {
        owners[name] = useStdin();
        return null;
    }
    const view = h(Fragment, null, h(Owner, {name: 'a'}), h(Owner, {name: 'b'}));
    await observe(view, {stdin}, async () => {
        trace.push(String(owners.a.isRawModeSupported), String(owners.b.isRawModeSupported));
        const source = owners.a.stdin;
        source.pause();
        source.on('data', chunk => trace.push('data-' + chunk));
        stdin.write('x');
        trace.push('read-' + owners.b.stdin.read(1));
        const incoming = once(source, 'data');
        source.resume();
        stdin.write('é');
        await incoming;

        const steps = owners.a.isRawModeSupported
            ? ['a+', 'b+', 'a-', 'b-', 'a+', 'a-b+', 'b-', 'a+']
            : ['a+', 'a-'];
        if (kind === 'denied') steps.unshift('a+');
        for (const step of steps) {
            trace.push(step);
            for (const [, name, op] of step.matchAll(/([ab])([+-])/g)) {
                try {
                    owners[name].setRawMode(op === '+');
                } catch (error) {
                    if (error.message.startsWith('Raw mode is not supported')) trace.push('unsupported');
                    else if (error.message === 'denied') trace.push(error.message);
                    else throw error;
                }
            }
            await Promise.resolve();
        }
        trace.push('unmount');
    });
    return trace.join(',');
}

export async function raw(observe) {
    const snapshots = [];
    for (const kind of ['tty', 'pipe', 'missing', 'denied']) {
        snapshots.push(await exercise(observe, kind));
    }
    return snapshots.join('\0');
}
