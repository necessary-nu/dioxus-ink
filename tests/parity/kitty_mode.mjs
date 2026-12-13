import { execFileSync } from 'node:child_process';
import { PassThrough } from 'node:stream';
import { pathToFileURL } from 'node:url';
import { createElement as h } from 'react';
import { render, Text, useApp, useInput } from 'ink';

const KITTY_RE = /\x1b\[\?u|\x1b\[>\d+u|\x1b\[<u/g;

const STREAM_CASES = [
    ['tty-auto', true, true, undefined],
    ['pipe-both', false, false, undefined],
    ['pipe-in', false, true, undefined],
    ['pipe-out', true, false, undefined],
    ['tty-off', true, true, false],
    ['tty-on', true, true, true],
    ['pipe-out-on', true, false, true],
];

const MODE_CASES = [
    ['omitted', undefined],
    ['disabled', { mode: 'disabled' }],
    ['default', {}],
    ['auto', { mode: 'auto', flags: ['reportEventTypes', 'reportAssociatedText'] }],
    ['enabled-default', { mode: 'enabled' }],
    ['enabled-flags', { mode: 'enabled', flags: ['reportEventTypes'] }],
    ['enabled-empty', { mode: 'enabled', flags: [] }],
];

function extractKitty(text) {
    return (text.match(KITTY_RE) ?? []).join(',');
}

function escapeRaw(text) {
    return JSON.stringify(text);
}

async function flushTicks() {
    await new Promise(setImmediate);
}

function makeStreams(stdinIsTty, stdoutIsTty) {
    const stdin = Object.assign(new PassThrough(), {
        isTTY: stdinIsTty,
        ...(stdinIsTty ? { setRawMode() {} } : {}),
    });
    const stdout = Object.assign(new PassThrough(), {
        columns: 20,
        rows: 24,
        isTTY: stdoutIsTty,
    });
    const stderr = new PassThrough();
    let out = '';
    stdout.on('data', (chunk) => {
        out += chunk;
    });
    return {
        stdin,
        stdout,
        stderr,
        take() {
            const chunk = out;
            out = '';
            return chunk;
        },
    };
}

async function runMatrix() {
    const lines = [];
    for (const [envName, stdinTty, stdoutTty, interactive] of STREAM_CASES) {
        for (const [modeName, kittyKeyboard] of MODE_CASES) {
            const streams = makeStreams(stdinTty, stdoutTty);
            const options = {
                stdin: streams.stdin,
                stdout: streams.stdout,
                stderr: streams.stderr,
                patchConsole: false,
            };
            if (interactive !== undefined) options.interactive = interactive;
            if (kittyKeyboard !== undefined) options.kittyKeyboard = kittyKeyboard;
            const instance = render(h(Text, null, 'ready'), options);
            await instance.waitUntilRenderFlush();
            const mountBytes = streams.take();
            instance.unmount();
            await instance.waitUntilExit();
            const exitBytes = streams.take();
            const mountSeq = extractKitty(mountBytes);
            const exitSeq = extractKitty(exitBytes);
            const nonInteractive =
                interactive === false ||
                (interactive === undefined &&
                    (!stdoutTty ||
                        ['CI', 'CONTINUOUS_INTEGRATION'].some(
                            (key) =>
                                key in process.env &&
                                process.env[key] !== '0' &&
                                process.env[key] !== 'false',
                        )));
            const raw = nonInteractive
                ? `|raw=${escapeRaw(mountBytes)}|${escapeRaw(exitBytes)}`
                : '';
            lines.push(`${envName}/${modeName}:${mountSeq}|${exitSeq}${raw}`);
        }
    }
    return lines.join('\n') + '\n';
}

async function runLifecycleSession(
    controlledClock,
    kittyKeyboard,
    interactive,
    drive,
) {
    return controlledClock(async (advance) => {
        const streams = makeStreams(true, true);
        const keys = [];
        let app;
        function Panel() {
            app = useApp();
            useInput((input) => {
                if (input) keys.push(input);
            });
            return h(Text, null, 'ready');
        }
        const options = {
            stdin: streams.stdin,
            stdout: streams.stdout,
            stderr: streams.stderr,
            interactive,
            patchConsole: false,
            maxFps: 1000,
            ...(kittyKeyboard !== undefined ? { kittyKeyboard } : {}),
        };
        const instance = render(h(Panel), options);
        await instance.waitUntilRenderFlush();
        const steps = [];
        const mark = (label) => {
            const raw = streams.take();
            steps.push(`${label}=${extractKitty(raw)}`);
            return raw;
        };
        const send = async (chunk) => {
            streams.stdin.write(chunk);
            await flushTicks();
        };
        let rawTrace = '';
        await drive({
            advance: async (ms) => {
                advance(ms);
                await flushTicks();
            },
            send,
            mark,
            suspend: async (onSuspended) => {
                await app.suspendTerminal(async () => {
                    onSuspended();
                });
            },
            unmount: async () => {
                instance.unmount();
                await instance.waitUntilExit();
            },
            recordRaw: (text) => {
                rawTrace += text;
            },
        });
        const suffix = rawTrace ? `|raw=${escapeRaw(rawTrace)}` : '';
        return `${steps.join(';')}|keys=${keys.join(',')}${suffix}`;
    });
}

async function runLifecycle(controlledClock) {
    const sections = [];

    sections.push(
        'reply-before-deadline:' +
            (await runLifecycleSession(controlledClock, {}, true, async (s) => {
                s.mark('mount');
                await s.advance(199);
                s.mark('t199');
                await s.send('a\x1b[?0ub');
                s.mark('reply');
                await s.send('\x1b[?1u');
                s.mark('dup');
                await s.advance(200);
                await s.advance(250);
                s.mark('after');
                await s.unmount();
                s.mark('unmount');
            })),
    );

    sections.push(
        'reply-split-and-suspend:' +
            (await runLifecycleSession(
                controlledClock,
                { mode: 'auto', flags: ['reportEventTypes', 'reportAssociatedText'] },
                true,
                async (s) => {
                    s.mark('mount');
                    await s.advance(50);
                    await s.send('\x1b[?');
                    s.mark('part1');
                    await s.advance(60);
                    await s.send('31u');
                    s.mark('part2');
                    await s.advance(80);
                    await s.suspend(() => s.mark('suspend'));
                    s.mark('resume');
                    await s.unmount();
                    s.mark('unmount');
                },
            )),
    );

    sections.push(
        'reply-at-deadline:' +
            (await runLifecycleSession(
                controlledClock,
                { mode: 'auto', flags: ['reportEventTypes'] },
                true,
                async (s) => {
                    s.mark('mount');
                    await s.advance(199);
                    s.mark('t199');
                    await s.advance(200);
                    s.mark('t200');
                    await s.send('x\x1b[?1uy');
                    s.mark('late');
                    await s.unmount();
                    s.mark('unmount');
                },
            )),
    );

    sections.push(
        'reply-after-deadline:' +
            (await runLifecycleSession(controlledClock, {}, true, async (s) => {
                s.mark('mount');
                await s.advance(250);
                await s.send('\x1b[?1u');
                s.mark('late');
                await s.suspend(() => s.mark('suspend'));
                s.mark('resume');
                await s.unmount();
                s.mark('unmount');
            })),
    );

    sections.push(
        'cancel-on-suspend:' +
            (await runLifecycleSession(
                controlledClock,
                { mode: 'auto', flags: ['disambiguateEscapeCodes', 'reportEventTypes'] },
                true,
                async (s) => {
                    s.mark('mount');
                    await s.advance(50);
                    await s.suspend(() => s.mark('suspend'));
                    s.mark('resume');
                    await s.advance(60);
                    await s.send('k\x1b[?1u');
                    s.mark('after-cancel');
                    await s.advance(250);
                    s.mark('after');
                    await s.unmount();
                    s.mark('unmount');
                },
            )),
    );

    sections.push(
        'cancel-on-unmount:' +
            (await runLifecycleSession(controlledClock, {}, true, async (s) => {
                s.mark('mount');
                await s.advance(50);
                await s.unmount();
                s.mark('unmount');
                await s.advance(250);
                s.mark('after');
            })),
    );

    sections.push(
        'enabled-interactive-suspend:' +
            (await runLifecycleSession(
                controlledClock,
                { mode: 'enabled', flags: ['reportAllKeysAsEscapeCodes'] },
                true,
                async (s) => {
                    s.mark('mount');
                    await s.send('z\x1b[?1u');
                    s.mark('reply');
                    await s.suspend(() => s.mark('suspend'));
                    s.mark('resume');
                    await s.unmount();
                    s.mark('unmount');
                },
            )),
    );

    sections.push(
        'enabled-noninteractive-suspend:' +
            (await runLifecycleSession(
                controlledClock,
                { mode: 'enabled', flags: ['reportAllKeysAsEscapeCodes'] },
                false,
                async (s) => {
                    s.recordRaw(s.mark('mount') + '\0');
                    await s.suspend(() => s.recordRaw(s.mark('suspend') + '\0'));
                    s.recordRaw(s.mark('resume') + '\0');
                    await s.unmount();
                    s.recordRaw(s.mark('unmount'));
                },
            )),
    );

    return sections.join('\n') + '\n';
}

function cleanEnv(overrides) {
    const env = { ...process.env };
    delete env.CI;
    delete env.CONTINUOUS_INTEGRATION;
    return { ...env, ...overrides };
}

export async function kittyMode(controlledClock, binary) {
    const envs = [
        ['local', {}],
        ['ci', { CI: 'true' }],
        ['ci-secondary', { CI: 'false', CONTINUOUS_INTEGRATION: '1' }],
    ];
    const inkParts = [];
    const rustParts = [];
    for (const [label, overrides] of envs) {
        const opts = { env: cleanEnv(overrides), encoding: 'utf8', timeout: 8000 };
        inkParts.push(
            `[${label}]\n` +
                execFileSync(process.execPath, ['kitty_mode.mjs', 'matrix'], opts),
        );
        rustParts.push(
            `[${label}]\n` + execFileSync(binary, ['kitty-mode', 'matrix'], opts),
        );
    }
    inkParts.push('[lifecycle]\n' + (await runLifecycle(controlledClock)));
    rustParts.push(
        '[lifecycle]\n' +
            execFileSync(binary, ['kitty-mode', 'lifecycle'], {
                env: cleanEnv({}),
                encoding: 'utf8',
                timeout: 8000,
            }),
    );
    return [inkParts.join(''), rustParts.join('')];
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
    if (process.argv[2] === 'matrix') {
        process.stdout.write(await runMatrix());
    }
}
