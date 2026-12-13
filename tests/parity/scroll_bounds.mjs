import { PassThrough } from 'node:stream';
import { setTimeout as delay } from 'node:timers/promises';
import { createElement as h, useRef, useState } from 'react';
import { Box, Text, render, useBoxMetrics, useInput, useWindowSize } from 'ink';

export async function scrollBounds(_observe, terminal, rust) {
    const stdin = Object.assign(new PassThrough(), {
        isTTY: true,
        setRawMode() {},
    });
    const stdout = Object.assign(new PassThrough(), {
        columns: 11,
        rows: 7,
        isTTY: true,
    });
    let lastFrame = '';
    stdout.on('data', (data) => {
        const text = String(data);
        if (text.length > 0 && text !== '\n') {
            lastFrame = text;
        }
    });

    let latest;
    function ScrollPanel() {
        const { columns, rows } = useWindowSize();
        const [reqX, setReqX] = useState(0);
        const [reqY, setReqY] = useState(0);
        const [bordered, setBordered] = useState(true);
        const [mode, setMode] = useState('full');

        const viewportRef = useRef(null);
        const contentRef = useRef(null);
        const viewport = useBoxMetrics(viewportRef);
        const content = useBoxMetrics(contentRef);

        const maxX = Math.max(0, content.width - viewport.clientWidth);
        const maxY = Math.max(0, content.height - viewport.clientHeight);
        const offsetX = Math.max(0, Math.min(reqX, maxX));
        const offsetY = Math.max(0, Math.min(reqY, maxY));

        useInput((ch) => {
            if (ch === 'r') setReqX((v) => v + 1);
            else if (ch === 'l') setReqX((v) => v - 1);
            else if (ch === 'd') setReqY((v) => v + 1);
            else if (ch === 'u') setReqY((v) => v - 1);
            else if (ch === 'M') {
                setReqX(10);
                setReqY(10);
            } else if (ch === 'N') {
                setReqX(-3);
                setReqY(-2);
            } else if (ch === '0') {
                setReqX(0);
                setReqY(0);
            } else if (ch === '1') {
                setReqX(1);
                setReqY(0);
            } else if (ch === '2') {
                setReqX(0);
                setReqY(1);
            } else if (ch === '3') {
                setReqX(1);
                setReqY(1);
            } else if (ch === '4') {
                setReqX(4);
                setReqY(4);
            } else if (ch === 'b') setBordered((v) => !v);
            else if (ch === 'f') setMode('full');
            else if (ch === 'm') setMode('mid');
            else if (ch === 's') setMode('small');
        });

        latest = [
            columns,
            rows,
            offsetX,
            offsetY,
            maxX,
            maxY,
            viewport.clientWidth,
            viewport.clientHeight,
            content.width,
            content.height,
        ];

        const vpHeight = Math.max(3, rows - 3);
        const [contentWidth, padX, padBottom] =
            mode === 'full' ? [9, 0, 0] : mode === 'mid' ? [8, 1, 1] : [3, 0, 0];

        let children;
        if (mode === 'full') {
            children = [
                h(Text, { key: 'f0' }, 'A界B漢C'),
                h(Text, { key: 'f1', color: 'cyan', backgroundColor: 'blue' }, '😀e\u0301文字Z'),
                h(Text, { key: 'f2', backgroundColor: 'red' }, '01界23文4'),
                h(Text, { key: 'f3' }, '中a漢b界c'),
                h(Text, { key: 'f4' }, 'end界!'),
            ];
        } else if (mode === 'mid') {
            children = [
                h(Text, { key: 'm0', color: 'cyan', backgroundColor: 'blue' }, 'x界y文'),
                h(Text, { key: 'm1', backgroundColor: 'red' }, 'a😀b漢'),
                h(Text, { key: 'm2' }, 'hi界'),
            ];
        } else {
            children = [
                h(Text, { key: 's0', color: 'cyan', backgroundColor: 'blue' }, '界!'),
            ];
        }

        return h(
            Box,
            { flexDirection: 'column' },
            h(Text, null, 'TOP'),
            h(
                Box,
                { flexDirection: 'row' },
                h(
                    Box,
                    { flexDirection: 'column', flexShrink: 0 },
                    ...Array.from({ length: vpHeight }, (_, i) =>
                        h(Text, { key: 'l-' + i }, 'L' + i)
                    )
                ),
                h(
                    Box,
                    {
                        ref: viewportRef,
                        flexGrow: 1,
                        height: vpHeight,
                        borderStyle: bordered ? 'single' : undefined,
                        overflow: 'hidden',
                        flexDirection: 'row',
                        alignItems: 'flex-start',
                        contentOffsetX: offsetX,
                        contentOffsetY: offsetY,
                    },
                    h(
                        Box,
                        {
                            ref: contentRef,
                            flexDirection: 'column',
                            flexShrink: 0,
                            width: contentWidth,
                            paddingX: padX,
                            paddingBottom: padBottom,
                        },
                        ...children
                    )
                ),
                h(
                    Box,
                    { flexDirection: 'column', flexShrink: 0 },
                    ...Array.from({ length: vpHeight }, (_, i) =>
                        h(Text, { key: 'r-' + i }, 'R' + i)
                    )
                )
            ),
            h(Text, null, 'BOT')
        );
    }

    const app = render(h(ScrollPanel), {
        stdin,
        stdout,
        interactive: false,
        debug: true,
        maxFps: 0,
        patchConsole: false,
        kittyKeyboard: { mode: 'disabled' },
    });

    const settle = async () => {
        await delay(10);
        await app.waitUntilRenderFlush();
        await delay(0);
        await app.waitUntilRenderFlush();
    };

    const inkSteps = [];
    const record = async () => {
        await settle();
        inkSteps.push({ header: latest.join(' '), cols: latest[0], frame: lastFrame });
    };

    try {
        await record();
        const script = [
            { keys: 'r' },
            { keys: 'rd' },
            { keys: 'rd' },
            { keys: 'M' },
            { keys: 'N' },
            { keys: 'Mb' },
            { keys: '3' },
            { keys: '0' },
            { keys: 'bM' },
            { keys: 'm' },
            { keys: 's' },
            { keys: 'f' },
            { resize: [14, 9] },
            { resize: [17, 11] },
            { resize: [10, 6] },
            { keys: '4' },
            { resize: [7, 6] },
            { keys: '1' },
            { keys: '2' },
        ];

        for (const action of script) {
            if (action.keys) {
                for (const ch of action.keys) {
                    stdin.write(ch);
                    await delay(5);
                }
            } else {
                const [columns, rows] = action.resize;
                Object.assign(stdout, { columns, rows });
                stdout.emit('resize');
            }
            await record();
        }
    } finally {
        app.unmount();
        await app.waitUntilExit();
    }

    const rustSteps = rust('scroll-bounds').split('\0').map((entry) => {
        const newline = entry.indexOf('\n');
        const header = entry.slice(0, newline);
        const frame = entry.slice(newline + 1);
        const cols = Number(header.split(' ')[0]);
        return { header, cols, frame };
    });

    const evaluate = async (steps) => {
        const evaluated = [];
        for (const { header, cols, frame } of steps) {
            const plain = frame.replace(/\x1b\[[0-9;]*m/g, '').normalize('NFC');
            const [screen] = await terminal([frame], cols);
            evaluated.push([header, plain, screen.lines]);
        }
        return evaluated;
    };

    return [await evaluate(inkSteps), await evaluate(rustSteps)];
}
