import { createElement as h, useLayoutEffect, useRef } from 'react';
import { measureElement, useBoxMetrics } from 'ink';
import { box, column, text } from './strings.mjs';

export async function borderColors(observe) {
    const frame = (stage) => box({
        borderStyle: 'single',
        width: 5,
        height: 3,
        borderColor: 'cyan',
        borderBackgroundColor: 'magenta',
        borderDimColor: stage !== 2,
        ...(stage > 0 && stage < 4 ? {
            borderTopColor: 'red',
            borderRightColor: 'yellow',
            borderBottomColor: 'green',
            borderLeftColor: 'blue',
            borderTopBackgroundColor: 'blue',
            borderRightBackgroundColor: 'red',
            borderBottomBackgroundColor: 'yellow',
            borderLeftBackgroundColor: 'green',
            borderTopDimColor: stage === 2,
            borderRightDimColor: stage >= 2,
            borderBottomDimColor: stage >= 2,
            borderLeftDimColor: stage === 2,
        } : {}),
    }, text('x'));
    const snapshots = [];
    await observe(frame(0), { debug: true }, async (state, instance) => {
        await instance.waitUntilRenderFlush();
        snapshots.push(state.out);
        for (let stage = 1; stage <= 4; stage++) {
            state.out = '';
            instance.rerender(frame(stage));
            await instance.waitUntilRenderFlush();
            snapshots.push(state.out);
        }
    });
    return snapshots.join('\n');
}

export async function metrics(observe) {
    let element;
    function Measured() {
        const ref = useRef(null);
        const b = useBoxMetrics(ref);
        useLayoutEffect(() => {
            element = measureElement(ref.current);
        });
        return column(
            box(
                { ref, marginLeft: 1, borderStyle: 'single', width: '50%', paddingX: 1 },
                text('box')
            ),
            text([b.width, b.height, b.clientWidth, b.clientHeight].join(' '))
        );
    }
    const result = await observe(h(Measured));
    const { x, y, width, height, clientWidth, clientHeight } = element;
    return (
        [x, y, width, height, clientWidth, clientHeight].join(' ') + '\n' + result.out.slice(0, -1)
    );
}

export async function refs(observe) {
    const seen = new Map();
    const lines = [];
    let readings;
    function Panel({ stage }) {
        const primary = useRef(null);
        const sibling = useRef(null);
        const a = useBoxMetrics(primary);
        const b = useBoxMetrics(sibling);
        useLayoutEffect(() => {
            readings = [[primary, a], [sibling, b]];
        });
        const order = ['ab', 'ba', 'bc', 'b', 'bc', 'bc', 'bc'][stage];
        return box(
            { marginLeft: 1, marginTop: 1, paddingLeft: 2, paddingTop: 1 },
            ...[...order].map(key => box({
                key,
                id: 'duplicate',
                borderStyle: 'single',
                height: 3,
                width: { a: 4, b: 6, c: 5 }[key],
                ref: key === 'b' ? sibling : stage === 5 ? null : primary,
            }))
        );
    }
    await observe(h(Panel, { stage: 0 }), {}, async (_, app) => {
        for (let stage = 0; stage <= 6; stage++) {
            if (stage > 0) app.rerender(h(Panel, { stage }));
            await app.waitUntilRenderFlush();
            for (const [{ current }, local] of readings) {
                if (!current) {
                    if (local.hasMeasured) throw Error('Detached box still has metrics');
                    lines.push('-');
                    continue;
                }
                if (!local.hasMeasured) throw Error('Mounted box has no metrics');
                if (!seen.has(current)) seen.set(current, seen.size);
                const m = measureElement(current);
                lines.push([
                    seen.get(current), m.x, m.y, m.width, m.height, m.clientWidth, m.clientHeight,
                    local.left, local.top, local.width, local.height, local.clientWidth, local.clientHeight,
                ].join(' '));
            }
        }
    });
    return lines.join('\n') + '\n';
}

export async function insets(observe) {
    async function snapshot(step, fresh) {
        const panel = { current: null };
        const marker = { current: null };
        const view = (i) => box(
            { borderStyle: 'single', height: 7 },
            box(
                {
                    key: 'panel', ref: panel, marginLeft: 3, marginTop: 1,
                    ...(i < 2 ? { position: ['static', 'relative'][i], width: 5, height: 3 } : {}),
                    ...(i < 3 ? { top: 1, left: 1 } : {}),
                },
                text('O'), box({ ref: marker, position: 'absolute', top: 1, left: 1 }, text('+'))
            )
        );
        let sizes;
        const start = fresh ? step : 0;
        const result = await observe(view(start), {}, async (_, instance) => {
            for (let i = start + 1; i <= step; i++) {
                instance.rerender(view(i));
                await instance.waitUntilRenderFlush();
            }
            sizes = [panel, marker].map(ref => {
                const m = measureElement(ref.current);
                return [m.x, m.y, m.width, m.height].join(' ');
            });
        });
        return sizes.join('\n') + '\n' + result.out;
    }
    let result = '';
    for (let step = 0; step < 4; step++) {
        const updated = await snapshot(step, false);
        if (updated !== await snapshot(step, true)) throw Error('Ink style removal at step ' + step);
        result += updated;
    }
    return result;
}

export async function custom(observe) {
    const borderStyle = {
        topLeft: 'AA', top: 'ab', topRight: 'TT', right: 'rt',
        bottomRight: 'RB', bottom: '=-', bottomLeft: 'BL', left: 'lt',
    };
    const sizes = [];
    function Panel({ index, width, ...options }) {
        const ref = useRef(null);
        useLayoutEffect(() => {
            const m = measureElement(ref.current);
            sizes[index] = [m.width, m.height, m.clientWidth, m.clientHeight].join(' ');
        });
        return box({ ref, borderStyle, width, height: 4, ...options }, text('x'));
    }
    const result = await observe(column(
        h(Panel, { index: 0, width: 5 }),
        h(Panel, { index: 1, width: 5, borderLeft: false, borderBottom: false }),
        h(Panel, { index: 2, width: 2 }),
        h(Panel, { index: 3, width: 4, borderRight: false, borderTop: false })
    ));
    return sizes.join('\n') + '\n' + result.out;
}
