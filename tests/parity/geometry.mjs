import {createElement as h, useLayoutEffect, useRef} from 'react';
import {Box, Static, Text, measureElement, useBoxMetrics} from 'ink';

export async function geometry(observe) {
    let latest;
    function Panel({stage}) {
        const target = useRef(null);
        const local = useBoxMetrics(target);
        if (!latest && local.hasMeasured) throw Error('Measured before first layout');
        useLayoutEffect(() => {
            latest = {target, local};
        });
        const items = stage >= 4 ? [0, 1] : [0];
        let child;
        if (stage === 0 || stage === 7) {
            child = h(Box, {ref: target, width: 0, height: 0});
        } else if (stage !== 1 && stage !== 6) {
            child = h(Box, {
                marginLeft: stage >= 5 ? 3 : 1, marginTop: stage >= 5 ? 2 : 1,
                width: 13, height: 6, overflow: 'hidden',
                contentOffsetX: stage >= 3 ? 2 : 0, contentOffsetY: stage >= 3 ? 1 : 0,
            }, h(Box, {
                marginLeft: 1, width: 16, height: 8, flexShrink: 0, paddingLeft: 1, paddingTop: 1,
            }, h(Box, {
                ref: target, marginLeft: 2, marginTop: 1, width: 8, height: 4,
                borderStyle: 'single', paddingLeft: 1,
            }, h(Text, null, 'x'))));
        }
        return h(Box, {flexDirection: 'column'},
            h(Static, {items}, item => h(Text, {key: item}, 'history-' + item)), child);
    }
    const lines = [];
    let lastAttached;
    await observe(h(Panel, {stage: 0}), {maxFps: 0}, async (state, app) => {
        for (let stage = 0; stage <= 8; stage++) {
            if (stage > 0) app.rerender(h(Panel, {stage}));
            await app.waitUntilRenderFlush();
            const {target, local} = latest;
            if (target.current) lastAttached = target.current;
            // Keep the removed Ink element to exercise measurement after its layout node is freed.
            const m = measureElement(lastAttached);
            lines.push([
                state.out.split('\n').length - 1, Number(target.current !== null), Number(local.hasMeasured),
                m.x, m.y, m.width, m.height, m.clientWidth, m.clientHeight,
                local.left, local.top, local.width, local.height, local.clientWidth, local.clientHeight,
            ].join(' '));
        }
    });
    return lines.join('\n') + '\n';
}
