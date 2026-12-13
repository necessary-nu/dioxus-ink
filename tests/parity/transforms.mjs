import {createElement as h, useState} from 'react';
import {Box, Newline, Text, Transform, renderToString, useInput} from 'ink';
import {setTimeout as delay} from 'node:timers/promises';

const BEL = '\x07';
const ST = '\x1b\\';

// Parse every visible cell's full SGR state and OSC 8 link state so SGR/OSC
// nesting order can vary without weakening style, link or terminator checks.
function parseLine(line) {
    const cells = [];
    const linkEvents = [];
    let fg = null;
    let bg = null;
    let bold = false;
    let dim = false;
    let italic = false;
    let underline = false;
    let inverse = false;
    let strikethrough = false;
    let activeLink = null;
    for (let i = 0; i < line.length;) {
        if (line[i] === '\x1b' && line[i + 1] === '[') {
            const end = line.indexOf('m', i + 2);
            const parts = line.slice(i + 2, end).split(';');
            for (const code of parts) {
                if (code === '' || code === '0') {
                    fg = null;
                    bg = null;
                    bold = dim = italic = underline = inverse = strikethrough = false;
                } else if (code === '1') bold = true;
                else if (code === '2') dim = true;
                else if (code === '3') italic = true;
                else if (code === '4') underline = true;
                else if (code === '7') inverse = true;
                else if (code === '9') strikethrough = true;
                else if (code === '22') {
                    bold = false;
                    dim = false;
                } else if (code === '23') italic = false;
                else if (code === '24') underline = false;
                else if (code === '27') inverse = false;
                else if (code === '29') strikethrough = false;
                else if (code === '39') fg = null;
                else if (code === '49') bg = null;
                else if (/^(3[0-8]|9[0-7])$/.test(code)) fg = code;
                else if (/^(4[0-8]|10[0-7])$/.test(code)) bg = code;
            }
            i = end + 1;
            continue;
        }
        if (line[i] === '\x1b' && line[i + 1] === ']') {
            const bel = line.indexOf(BEL, i + 2);
            const st = line.indexOf(ST, i + 2);
            const end = bel !== -1 && (st === -1 || bel < st) ? bel + 1 : st + 2;
            const seq = line.slice(i, end);
            linkEvents.push(seq);
            activeLink = seq === `\x1b]8;;${BEL}` || seq === `\x1b]8;;${ST}` ? null : seq;
            i = end;
            continue;
        }
        cells.push([
            line[i],
            fg,
            bg,
            bold,
            dim,
            italic,
            underline,
            inverse,
            strikethrough,
            activeLink,
        ]);
        i++;
    }
    return {
        cells,
        linkEvents,
        endState: [fg, bg, bold, dim, italic, underline, inverse, strikethrough, activeLink],
    };
}

function normalizeCase(calls, output) {
    return {
        count: calls.length,
        calls: calls.map(([tag, index, input]) => [tag, index, parseLine(input)]),
        lines: output.split('\n').map(parseLine),
    };
}

function decodeCase(encoded) {
    const [rawCalls, output] = encoded.split('\x1d');
    const calls = rawCalls
        ? rawCalls.split('\x1e').map((entry) => {
            const [tag, index, input] = entry.split('\x1f');
            return [tag, Number(index), input];
        })
        : [];
    return normalizeCase(calls, output);
}

function runString(columns, build) {
    const calls = [];
    const rec = (tag, fn) => (line, index) => {
        calls.push([tag, index, line]);
        return fn(line, index);
    };
    const output = renderToString(build(rec), {columns});
    return normalizeCase(calls, output);
}

export async function transforms(observe, actual) {
    const prefix = '>>';
    const tagPrefix = '#';
    const baseUrl = 'https://row.test/';
    const stUrl = 'https://st.test/';
    const tag = 'N';
    const nestedUrl = 'https://n.test/';

    const reference = [
        runString(4, (rec) =>
            h(Transform, {transform: rec('out', (s, i) => `${prefix}${i}:${s}`)}, 'abcdef'),
        ),
        runString(6, (rec) =>
            h(
                Transform,
                {transform: rec('out', (s, i) => `\x1b[1m${tagPrefix}${i}:${s}\x1b[22m`)},
                `\x1b]8;id=1;https://a.test${BEL}hello world\x1b]8;;${BEL}`,
            ),
        ),
        runString(6, (rec) =>
            h(
                Transform,
                {transform: rec('out', (s, i) => `\x1b]8;id=${i};${baseUrl}${i}${BEL}${s}\x1b]8;;${BEL}`)},
                h(Text, {color: 'red', underline: true}, 'hello world'),
            ),
        ),
        runString(10, (rec) =>
            h(
                Transform,
                {transform: rec('out', (s, i) => `\x1b]8;id=${i};${stUrl}${i}${ST}${s}\x1b]8;;${ST}`)},
                'ab\ncd',
            ),
        ),
        runString(10, (rec) =>
            h(
                Box,
                {flexDirection: 'column', overflow: 'hidden', height: 2, contentOffsetY: 1},
                h(
                    Box,
                    {flexDirection: 'column', height: 4, flexShrink: 0},
                    h(Transform, {transform: rec('out', (s, i) => `${i}:${s}`)}, 'a\nb\nc\nd'),
                ),
            ),
        ),
        runString(6, (rec) =>
            h(
                Box,
                {
                    flexDirection: 'column',
                    width: 6,
                    height: 3,
                    borderStyle: 'single',
                    overflow: 'hidden',
                    contentOffsetX: 1,
                    contentOffsetY: 1,
                },
                h(
                    Box,
                    {flexDirection: 'column', width: 8, height: 4, flexShrink: 0},
                    h(
                        Transform,
                        {transform: rec('out', (s, i) => `${i}:${s}`)},
                        '012345\nabcdef\nABCDEF\n987654',
                    ),
                ),
            ),
        ),
        runString(4, (rec) =>
            h(
                Box,
                {width: 4, overflow: 'hidden', contentOffsetX: 1},
                h(
                    Box,
                    {width: 6, flexShrink: 0},
                    h(
                        Transform,
                        {transform: rec('out', (s, i) => `[${i}:${s}]`)},
                        `\x1b]8;;https://a.test${BEL}界bc界\x1b]8;;${BEL}`,
                    ),
                ),
            ),
        ),
        runString(4, (rec) =>
            h(
                Box,
                {flexDirection: 'column'},
                h(
                    Box,
                    {flexDirection: 'column', overflow: 'hidden', height: 1, contentOffsetY: 5},
                    h(
                        Box,
                        {flexDirection: 'column', height: 3, flexShrink: 0},
                        h(Transform, {transform: rec('off', (s, i) => `${i}:${s}`)}, 'a\nb\nc'),
                    ),
                ),
                h(
                    Box,
                    {overflow: 'hidden', width: 0, height: 1},
                    h(
                        Box,
                        {width: 6, flexShrink: 0},
                        h(Transform, {transform: rec('zero', (s, i) => `${i}:${s}`)}, 'abcdef'),
                    ),
                ),
                h(
                    Box,
                    {flexDirection: 'column', display: 'none'},
                    h(Transform, {transform: rec('none', (s, i) => `${i}:${s}`)}, 'hidden'),
                ),
                h(Transform, {transform: rec('empty', (s, i) => `${i}:${s}`)}, ''),
            ),
        ),
        runString(3, (rec) =>
            h(
                Box,
                {flexDirection: 'column'},
                h(
                    Box,
                    {flexDirection: 'column', width: 3, overflow: 'hidden', contentOffsetX: 3},
                    h(
                        Box,
                        {flexDirection: 'column', width: 6, flexShrink: 0},
                        h(
                            Transform,
                            {transform: rec('clip', (s, i) => `${i}:${s || 'EMPTY'}`)},
                            'abcdef\nxy',
                        ),
                    ),
                ),
                h(Transform, {transform: rec('blank', (s, i) => `${i}[${s}]`)}, 'a\n\nc'),
            ),
        ),
        runString(6, (rec) =>
            h(
                Box,
                {flexDirection: 'column'},
                h(
                    Box,
                    {flexDirection: 'column', width: 3},
                    h(
                        Text,
                        {wrap: 'hard', color: 'green'},
                        'a',
                        h(
                            Transform,
                            {transform: rec('wrap', (s, i) => `${tag}${i}${s.toUpperCase()}`)},
                            'cat',
                            h(Newline),
                            'dog',
                        ),
                        'z',
                    ),
                ),
                h(
                    Text,
                    {wrap: 'truncate-end', color: 'red'},
                    h(
                        Transform,
                        {transform: rec('trunc', (s, i) => `${tag}${i}:${s.toUpperCase()}`)},
                        'abcdefg\nhijklm',
                    ),
                ),
            ),
        ),
        runString(6, (rec) =>
            h(
                Text,
                {color: 'red'},
                h(
                    Transform,
                    {
                        transform: rec(
                            'in',
                            (s, i) => `\x1b]8;;${nestedUrl}${i}${BEL}\x1b[1m${s}\x1b[22m\x1b]8;;${BEL}`,
                        ),
                    },
                    'hello world',
                ),
            ),
        ),
        runString(5, (rec) =>
            h(
                Box,
                {flexDirection: 'column', overflow: 'hidden', height: 1, contentOffsetY: 5},
                h(
                    Box,
                    {flexDirection: 'column', height: 3, flexShrink: 0},
                    h(Text, null, h(Transform, {transform: rec('in', (s, i) => `${i}:${s}`)}, 'a\nb\nc')),
                    h(Transform, {transform: rec('out', (s, i) => `${i}:${s}`)}, 'x\ny\nz'),
                ),
            ),
        ),
        runString(6, (rec) =>
            h(
                Transform,
                {transform: rec('out', (s, i) => `\x1b]8;;https://row.test/${i}${BEL}${i}:${s}\x1b]8;;${BEL}`)},
                h(
                    Text,
                    {color: 'green'},
                    'x',
                    h(
                        Transform,
                        {transform: rec('in', (s, i) => `\x1b[1m${i}>${s}\x1b[22m`)},
                        h(Text, {color: 'red'}, 'ab\ncdef'),
                    ),
                    'y',
                ),
            ),
        ),
        runString(10, (rec) =>
            h(
                Box,
                {flexDirection: 'column'},
                h(
                    Box,
                    {backgroundColor: 'blue'},
                    h(Transform, {transform: rec('direct', (s, i) => `${i}:${s}`)}, 'hi'),
                ),
                h(
                    Box,
                    {backgroundColor: 'blue'},
                    h(Transform, {transform: rec('child-text', (s, i) => `${i}:${s}`)}, h(Text, null, 'hi')),
                ),
                h(
                    Box,
                    {backgroundColor: 'blue'},
                    h(
                        Text,
                        {backgroundColor: 'yellow'},
                        h(
                            Transform,
                            {transform: rec('nested', (s, i) => `${i}:${s}`)},
                            h(Text, {color: 'red'}, 'hi'),
                        ),
                    ),
                ),
            ),
        ),
        runString(12, (rec) =>
            h(
                Box,
                {flexDirection: 'column'},
                h(
                    Text,
                    {color: 'green', bold: true},
                    h(Transform, {transform: rec('rst', () => '\x1b[34mX\x1b[39mY\x1b[0mZ')}, 'a'),
                ),
                h(
                    Text,
                    {color: 'green'},
                    h(Transform, {transform: rec('sgr', () => '\x1b[31mred')}, 'a'),
                    'after',
                ),
                h(
                    Text,
                    null,
                    h(Transform, {transform: rec('lnk', () => `\x1b]8;;https://a.test${BEL}link`)}, 'a'),
                    'after',
                ),
            ),
        ),
    ];

    const liveCalls = [];
    const liveStages = [];
    function Live() {
        const [step, setStep] = useState(0);
        useInput(() => setStep((s) => s + 1));
        const label = ['A', 'BB', 'CCC'][step];
        const tin = (s, i) => {
            liveCalls.push(['in', i, s]);
            return `${label}:${s}`;
        };
        const tout = (s, i) => {
            liveCalls.push(['out', i, s]);
            return `\x1b]8;;https://step.test/${step}/${i}${BEL}${label}>${s}\x1b]8;;${BEL}`;
        };
        return h(
            Box,
            {flexDirection: 'column'},
            h(Text, {color: 'green'}, h(Transform, {transform: tin}, 'x')),
            h(Transform, {transform: tout}, 'y'),
        );
    }
    const stdout = Object.assign(new (await import('node:stream')).PassThrough(), {
        columns: 16,
        rows: 10,
        isTTY: true,
    });
    const frames = [];
    stdout.on('data', (chunk) => frames.push(String(chunk)));
    await observe(h(Live), {stdout, interactive: false, debug: true}, async ({stdin}, instance) => {
        for (let step = 0; step < 3; step++) {
            if (step > 0) {
                stdin.write('\r');
                await delay(10);
                await instance.waitUntilRenderFlush();
            }
            const output = frames.at(-1).replace(/\n$/, '');
            liveStages.push(normalizeCase(liveCalls.splice(0), output));
        }
    });
    reference.push(liveStages);

    const actualParts = actual.split('\0');
    const actualLive = actualParts.pop().split('\x1c').map(decodeCase);
    return [reference, [...actualParts.map(decodeCase), actualLive]];
}
