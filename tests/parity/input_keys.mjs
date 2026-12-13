import {createElement as h, useState} from 'react';
import {useInput} from 'ink';

const FLAG_ORDER = [
    'upArrow',
    'downArrow',
    'leftArrow',
    'rightArrow',
    'pageDown',
    'pageUp',
    'home',
    'end',
    'return',
    'escape',
    'tab',
    'backspace',
    'delete',
    'ctrl',
    'shift',
    'meta',
    'super',
    'hyper',
    'capsLock',
    'numLock',
];

export function formatKeyEvent(input, key) {
    const flags = FLAG_ORDER.filter(name => key[name]);
    const phase = key.eventType ?? 'none';
    return `${JSON.stringify(input)}:${flags.join('+')}:${phase}`;
}

function formatEvent(tag, input, key) {
    return `${tag}:${formatKeyEvent(input, key)}`;
}

export async function flushTicks() {
    await new Promise(setImmediate);
    await new Promise(setImmediate);
}

async function runSession(observe, controlledClock, drive) {
    return controlledClock(async advance => {
        const trace = [];
        let now = 0;
        function Listener() {
            const [stage, setStage] = useState(0);
            const first = (input, key) => {
                trace.push(formatEvent('h1', input, key));
                if (input === '!') {
                    setStage(1);
                }
            };
            const second = (input, key) => {
                trace.push(formatEvent('h2', input, key));
                if (input === '@') {
                    setStage(2);
                }
            };
            const third = (input, key) => {
                trace.push(formatEvent('h3', input, key));
            };
            useInput(stage === 0 ? first : stage === 1 ? second : third);
            useInput((input, key) => {
                if (input === '!' || input === '@' || input === 'check') {
                    trace.push(`peer:${JSON.stringify(input)}:${key.eventType ?? 'none'}`);
                }
            });
            return null;
        }
        await observe(h(Listener), {exitOnCtrlC: false}, async ({stdin}, instance) => {
            const send = async chunk => {
                stdin.write(chunk);
                await flushTicks();
                await instance.waitUntilRenderFlush();
            };
            const sendFlushed = async chunk => {
                stdin.write(chunk);
                await flushTicks();
                now += 20;
                advance(now);
                await flushTicks();
                await instance.waitUntilRenderFlush();
            };
            await drive(send, sendFlushed);
        });
        return trace.join('|');
    });
}

export async function inputKeys(observe, controlledClock) {
    const sections = [];

    sections.push(await runSession(observe, controlledClock, async send => {
        for (const seq of [
            'hello',
            '!',
            'check',
            '@',
            'check',
            'a',
            'hello',
            'é界',
            'a\rb\tc\nd',
            ' ',
            '\r',
            '\n',
            '\x1bOM',
            '\x1b\r',
            '\x1b[97;1;97:98u',
            '\x1b[13;1;10u',
            '\x1b[9;1;9u',
            '\x1b[57414u',
        ]) {
            await send(seq);
        }
    }));

    sections.push(await runSession(observe, controlledClock, async send => {
        await send('!');
        await send('@');
        for (const seq of [
            '\x1b[A',
            '\x1b[B',
            '\x1b[C',
            '\x1b[D',
            '\x1bOA',
            '\x1bOB',
            '\x1bOC',
            '\x1bOD',
            '\x1b[1;5A',
            '\x1b[1;2:2B',
            '\x1b[1;3:3C',
            '\x1b[1;1:1D',
            '\x1b[57419u',
            '\x1b[57420u',
            '\x1b[57417u',
            '\x1b[57418u',
            '\x1b[5~',
            '\x1b[6~',
            '\x1b[[5~',
            '\x1b[[6~',
            '\x1b[5;1:2~',
            '\x1b[6;1:3~',
            '\x1b[57421u',
            '\x1b[57422u',
            '\x1b[H',
            '\x1b[F',
            '\x1b[1~',
            '\x1b[4~',
            '\x1b[7~',
            '\x1b[8~',
            '\x1bOH',
            '\x1bOF',
            '\x1b[1;1:2H',
            '\x1b[1;1:3F',
            '\x1b[57423u',
            '\x1b[57424u',
        ]) {
            await send(seq);
        }
    }));

    sections.push(await runSession(observe, controlledClock, async (send, sendFlushed) => {
        await send('!');
        await send('@');
        await sendFlushed('\x1b');
        await sendFlushed('\x1b\x1b');
        for (const seq of [
            '\x1b[27u',
            '\x1b[27;3u',
            '\x1b[27;1:3u',
            '\x7f',
            '\x08',
            '\x1b\x7f',
            '\x1b\x08',
            '\x1b[127u',
            '\x1b[127;1:2u',
            '\x1b[127;1:3u',
            '\x1b[3~',
            '\x1b[3;1:2~',
            '\x1b[3;1:3~',
            '\x1b[3$',
            '\x1b[3^',
            '\x1b[57426u',
        ]) {
            await send(seq);
        }
    }));

    sections.push(await runSession(observe, controlledClock, async send => {
        await send('!');
        await send('@');
        for (const seq of [
            '\x00',
            '\x1b\x00',
            '\x1b[32;5u',
            '\x01',
            '\x03',
            '\x1a',
            '\x1b\x01',
            '\x1b\n',
            '\x1c',
            '\x1d',
            '\x1e',
            '\x1f',
            '\x1b[97;5u',
            '\x1b[97;5:2u',
            '\x1b[97;5:3u',
            '\x1b[97;6u',
        ]) {
            await send(seq);
        }
    }));

    sections.push(await runSession(observe, controlledClock, async send => {
        await send('!');
        await send('@');
        for (const seq of [
            'A',
            'Z',
            '\x1bA',
            'a',
            'AB',
            'É',
            '\x1bÉ',
            '\x1b[65u',
            '\x1b[65;2u',
            '\x1b[Z',
            '\x1b[a',
        ]) {
            await send(seq);
        }
    }));

    sections.push(await runSession(observe, controlledClock, async send => {
        await send('!');
        await send('@');
        for (const seq of [
            '\x1bOP',
            '\x1b[15~',
            '\x1b[1;5R',
            '\x1b[[A',
            '\x1b[2~',
            '\x1b[2$',
            '\x1b[E',
            '\x1b[57427~',
            '\x1b[57376u',
            '\x1b[57358u',
            '\x1b[57428u',
            '\x1b[57441u',
            '\x1b[57399u',
            '\x1b[9999999u',
        ]) {
            await send(seq);
        }
    }));

    return sections.join('\n') + '\n';
}
