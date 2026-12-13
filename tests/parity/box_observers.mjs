import {createElement as h, memo, useLayoutEffect, useRef} from 'react';
import {Box, Text, measureElement, useBoxMetrics} from 'ink';

export async function boxObservers(observe) {
    const changes = [[], []];
    const seen = new Map();
    let ownerCommits = 0;
    let tracked;

    const Watch = memo(function Watch({target, slot}) {
        const b = useBoxMetrics(target);
        useLayoutEffect(() => {
            changes[slot].push(b.hasMeasured
                ? [b.left, b.top, b.width, b.height, b.clientWidth, b.clientHeight].join(',')
                : '-');
        });
        return null;
    });
    const Owner = memo(function Owner({target, revision}) {
        useLayoutEffect(() => { ownerCommits++; });
        if (revision === 4) return null;
        return h(Box, {
            key: Math.min(revision, 2), id: 'same', ref: target,
            width: revision >= 2 ? 6 : 5, height: revision >= 2 ? 4 : 3,
            marginTop: revision >= 2 ? 1 : 0,
            borderStyle: revision === 2 ? 'single' : undefined,
        });
    });
    function Panel({stage}) {
        const target = useRef(null);
        const peer = useRef(null);
        tracked = target;
        return h(Box, {width: 16, height: 5, marginLeft: stage >= 3 ? 2 : 0, marginTop: stage >= 3 ? 1 : 0},
            h(Box, {width: stage >= 1 ? 4 : 2}, h(Text, null, stage >= 2 ? 'y' : 'x')),
            h(Owner, {target, revision: Math.max(0, stage - 4)}),
            h(Box, {id: 'same', ref: peer, width: stage >= 4 ? 3 : 2, height: 3}),
            h(Watch, {target, slot: 0}), h(Watch, {target: peer, slot: 1}));
    }

    const lines = [];
    await observe(h(Panel, {stage: 0}), {maxFps: 0}, async (_, app) => {
        for (let stage = 0; stage <= 9; stage++) {
            if (stage > 0) app.rerender(h(Panel, {stage}));
            await app.waitUntilRenderFlush();
            const node = tracked.current;
            let position = '-';
            if (node) {
                if (!seen.has(node)) seen.set(node, seen.size);
                const {x, y} = measureElement(node);
                position = [seen.get(node), x, y].join(',');
            }
            lines.push([ownerCommits, position, ...changes.map(events => events.splice(0).join(';'))].join('|'));
        }
    });
    return lines.join('\n') + '\n';
}
