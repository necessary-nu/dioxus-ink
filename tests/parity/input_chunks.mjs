import {createElement as h} from 'react';
import {useInput, usePaste} from 'ink';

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

const SPLIT_SEQUENCES = [
    '\x1b[A',
    '\x1b[1;5A',
    '\x1b[1;2B',
    '\x1b[1;3C',
    '\x1b[1;6D',
    '\x1b[1;9A',
    '\x1b[Z',
    '\x1b[1~',
    '\x1b[3~',
    '\x1b[4~',
    '\x1b[5~',
    '\x1b[6~',
    '\x1b[7~',
    '\x1b[8~',
    '\x1b[15;2~',
    '\x1b[1;5R',
    '\x1b[[A',
    '\x1b[[5~',
    '\x1b[a',
    '\x1b[2$',
    '\x1b[3^',
    '\x1bOA',
    '\x1bOM',
    '\x1bOP',
    '\x1bO2P',
    '\x1bO1;5P',
    '\x1bOa',
    '\x1b\x1b[A',
    '\x1b\x1b[1;5A',
    '\x1b\x1bOM',
    '\x1b\x1bOA',
    '\x1b\x1b[2$',
    '\x1ba',
    '\x1bA',
    '\x1b\r',
    '\x1b\x7f',
    '\x1b\n',
    '\x1b\x1ba',
    '\x1b[\x01',
];

const SPLIT_REPLIES = [
    '\x1b[?62;22c',
    '\x1b[?1u',
    '\x1b[12;34R',
    '\x1b[<0;10;20M',
];

function formatKey(input, key) {
    const flags = FLAG_ORDER.filter(name => key[name]);
    return `${JSON.stringify(input)}:${flags.join('+')}`;
}

async function flushTicks() {
    await new Promise(setImmediate);
}

async function runSession(observe, exitOnCtrlC, drive) {
    const trace = [];
    function Listener() {
        useInput((input, key) => trace.push(formatKey(input, key)));
        usePaste(text => trace.push(`paste:${JSON.stringify(text)}`));
        return null;
    }
    await observe(h(Listener), {exitOnCtrlC}, async ({stdin}) => {
        const send = async chunk => {
            stdin.write(chunk);
            await flushTicks();
        };
        await drive(send, trace);
    });
    return trace.join('|');
}

export async function inputChunks(observe, controlledClock) {
    const sections = [];

    sections.push(await runSession(observe, false, async send => {
        for (const chunk of [
            'hello',
            'a\rb\tc\nd',
            'é界',
            'AB',
            'a\x7f\x7f\x08b\x03c',
            '\x7f\x08\x03',
            '\r',
            '\n',
            '\t',
            '\x00',
            '\x01',
        ]) {
            await send(chunk);
        }
    }));

    sections.push(await runSession(observe, false, async send => {
        for (const seq of SPLIT_SEQUENCES) {
            await send(seq);
            for (let cut = 1; cut < seq.length; cut++) {
                await send(seq.slice(0, cut));
                await send(seq.slice(cut));
            }
            for (const ch of seq) {
                await send(ch);
            }
        }
    }));

    sections.push(await controlledClock(async advance =>
        runSession(observe, false, async (send, trace) => {
            await send('\x1b');
            advance(19);
            await flushTicks();
            trace.push('@19');
            advance(20);
            await flushTicks();
            trace.push('@20');

            await send('\x1b');
            advance(35);
            await flushTicks();
            trace.push('@35');
            await send('[1;');
            advance(54);
            await flushTicks();
            trace.push('@54');
            await send('5A');
            advance(80);
            await flushTicks();
            trace.push('@80');

            await send('\x1b[');
            advance(99);
            await flushTicks();
            trace.push('@99');
            advance(100);
            await flushTicks();
            trace.push('@100');

            await send('\x1b[1;');
            advance(120);
            await flushTicks();
            trace.push('@120');

            await send('\x1bO');
            advance(140);
            await flushTicks();
            trace.push('@140');

            await send('\x1bO1;');
            advance(160);
            await flushTicks();
            trace.push('@160');

            await send('\x1b\x1b');
            advance(180);
            await flushTicks();
            trace.push('@180');

            await send('\x1b[20');
            advance(200);
            await flushTicks();
            trace.push('@200');

            await send('\x1b[200');
            advance(250);
            await flushTicks();
            trace.push('@250');
            await send('~hello\nworld\x1b[201~');
            trace.push('@250-end');
        })
    ));

    sections.push(await runSession(observe, false, async send => {
        await send(
            'pre'
            + '\x1b[?0u\x1b[?1u\x1b[?31u'
            + '\x1b[?62;22c\x1b[>0;276;0c\x1b[12;34R'
            + '\x1b[I\x1b[O\x1b[<0;10;20M\x1b[<0;10;20m'
            + '\x1b[?2026;1$y\x1bOZ\x1bO1;5Z\x1b[999~'
            + 'post',
        );
        for (const reply of SPLIT_REPLIES) {
            for (let cut = 1; cut < reply.length; cut++) {
                await send('<' + reply.slice(0, cut));
                await send(reply.slice(cut) + '>');
            }
        }
    }));

    sections.push(await runSession(observe, true, async send => {
        await send('ok\x03after');
    }));

    return sections.join('\n') + '\n';
}
