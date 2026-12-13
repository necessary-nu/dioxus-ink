import { execFileSync } from 'node:child_process';
import { PassThrough, Writable } from 'node:stream';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { createElement as h, useEffect } from 'react';
import { render, Text, useApp, useInput, usePaste } from 'ink';

function classifyResolved(value) {
    if (value === undefined) return 'empty';
    if (typeof value === 'number') return 'int:' + value;
    return 'other:' + typeof value;
}

function summarizeTeardown(bytes) {
    const pasteCount = (bytes.match(/\x1b\[\?2004l/g) ?? []).length;
    const kittyCount = (bytes.match(/\x1b\[<u/g) ?? []).length;
    const altCount = (bytes.match(/\x1b\[\?1049l/g) ?? []).length;
    const pasteIdx = bytes.indexOf('\x1b[?2004l');
    const kittyIdx = bytes.indexOf('\x1b[<u');
    const altIdx = bytes.indexOf('\x1b[?1049l');
    const lastCursorIdx = bytes.lastIndexOf('\x1b[?25h');
    return {
        pasteCount,
        kittyCount,
        altCount,
        pasteBeforeKitty: pasteIdx >= 0 && kittyIdx >= 0 && pasteIdx < kittyIdx,
        kittyBeforeAlt: kittyIdx >= 0 && altIdx >= 0 && kittyIdx < altIdx,
        altBeforeCursor: altIdx >= 0 && lastCursorIdx > altIdx,
    };
}

async function runInkCase(name, { exitError = false, mode = 'normal' }) {
    const events = [];
    let rawDisables = 0;
    let cleanupRuns = 0;
    let writeCalls = 0;
    let allBytes = '';
    let teardownBytes = '';
    let inTeardown = false;
    let failOnce = mode === 'fail-kitty' ? '\x1b[<u' : null;

    const stdin = Object.assign(new PassThrough(), {
        isTTY: true,
        setRawMode(on) {
            if (!on) {
                rawDisables++;
                events.push('RAW_OFF');
            }
        },
    });
    const stdout = Object.assign(
        new Writable({
            write(chunk, _, done) {
                const raw = String(chunk);
                allBytes += raw;
                if (inTeardown) {
                    teardownBytes += raw;
                    events.push('W:' + raw);
                }
                done();
            },
        }),
        { isTTY: true, columns: 40, rows: 10 },
    );
    const origWrite = stdout.write.bind(stdout);
    stdout.write = (chunk, ...args) => {
        writeCalls++;
        const raw = String(chunk);
        if (inTeardown && failOnce && raw.includes(failOnce)) {
            failOnce = null;
            throw new Error('single-write-fail');
        }
        return origWrite(chunk, ...args);
    };

    let triggerExit;
    function App() {
        const { exit } = useApp();
        triggerExit = exit;
        useInput(() => {});
        usePaste(() => {});
        useEffect(
            () => () => {
                cleanupRuns++;
                events.push('CLEANUP');
            },
            [],
        );
        return h(Text, null, 'ready');
    }

    const inst = render(h(App), {
        stdin,
        stdout,
        interactive: true,
        alternateScreen: true,
        kittyKeyboard: { mode: 'enabled' },
        patchConsole: false,
    });
    await inst.waitUntilRenderFlush();
    events.length = 0;
    inTeardown = true;

    if (mode === 'destroy') {
        stdout.destroy();
    } else if (mode === 'end') {
        stdout.end();
    }

    if (exitError) {
        triggerExit(new Error('app-failed'));
    } else {
        triggerExit(7);
    }
    triggerExit(99);

    let outcome;
    try {
        outcome = classifyResolved(await inst.waitUntilExit());
    } catch (error) {
        outcome = 'err:' + error.message;
    }

    const writesAfter = writeCalls;
    const rawAfter = rawDisables;
    inst.unmount();
    const repeatWrites = writeCalls - writesAfter;
    const repeatRaw = rawDisables - rawAfter;
    const cleanupPos = events.indexOf('CLEANUP');
    const altPos = events.findIndex((e) => e.includes('\x1b[?1049l'));
    const cleanupBeforeAlt = cleanupPos >= 0 && altPos >= 0 && cleanupPos < altPos;

    return {
        name,
        outcome,
        rawDisables,
        cleanupRuns,
        cleanupBeforeAlt,
        listenersAfter: stdin.listenerCount('readable') + stdout.listenerCount('resize'),
        repeatWrites,
        repeatRaw,
        teardownBytes,
        allBytes,
    };
}

function runPtySignal(command, sigName) {
    const script = `
import json, os, pty, select, signal, subprocess, sys, termios, time
from terminal import resize, read_until

sig = getattr(signal, sys.argv[1])
cmd = sys.argv[2:]
master, slave = pty.openpty()
resize(slave, 40)
before = termios.tcgetattr(slave)
r_err, w_err = os.pipe()
child = subprocess.Popen(cmd, stdin=slave, stdout=slave, stderr=w_err)
os.close(w_err)
try:
    init = read_until(master, b"ready-sig")
    if "\\x1b[?2004h" not in init:
        init += read_until(master, b"\\x1b[?2004h")
    raw_during = not (termios.tcgetattr(slave)[3] & termios.ICANON)
    child.send_signal(sig)
    end = bytearray()
    deadline = time.monotonic() + 5
    while child.poll() is None and time.monotonic() < deadline:
        if select.select([master], [], [], 0.02)[0]:
            end.extend(os.read(master, 65536))
    status = child.wait(1)
    while select.select([master], [], [], 0.02)[0]:
        end.extend(os.read(master, 65536))
    err = os.read(r_err, 65536).decode()
    after = termios.tcgetattr(slave)
    for s in (before, after):
        s[3] &= ~getattr(termios, "PENDIN", 0)
    print(json.dumps({
        "status": status,
        "rawDuring": raw_during,
        "termiosRestored": after == before,
        "cleanupRan": "CLEANUP" in err,
        "init": init,
        "end": end.decode(),
    }))
finally:
    os.close(r_err)
    if child.poll() is None:
        child.kill()
        child.wait()
    os.close(slave)
    os.close(master)
`;
    return JSON.parse(
        execFileSync('python3', ['-B', '-c', script, sigName, ...command], {
            encoding: 'utf8',
            timeout: 15000,
        }),
    );
}

async function normalizeStreamCase(record, terminal) {
    const summary = summarizeTeardown(record.teardownBytes);
    const base = [
        record.name,
        record.outcome,
        record.rawDisables,
        record.cleanupRuns,
        record.cleanupBeforeAlt,
        record.listenersAfter,
        record.repeatWrites,
        record.repeatRaw,
        summary.pasteCount,
        summary.kittyCount,
        summary.altCount,
        summary.pasteBeforeKitty,
        summary.kittyBeforeAlt,
        summary.altBeforeCursor,
    ];
    if (record.name.startsWith('destroyed-') || record.name.startsWith('ended-')) {
        return base;
    }
    const [screen] = await terminal([record.allBytes], 40);
    return [...base, screen.buffer, screen.paste, screen.cursor[2]];
}

async function normalizeSignalCase(name, res, terminal) {
    const summary = summarizeTeardown(res.end);
    const [screen] = await terminal([res.init + res.end], 40);
    return [
        name,
        res.status,
        res.rawDuring,
        res.termiosRestored,
        res.cleanupRan,
        summary.pasteCount,
        summary.kittyCount,
        summary.altCount,
        summary.pasteBeforeKitty,
        summary.kittyBeforeAlt,
        summary.altBeforeCursor,
        screen.buffer,
        screen.paste,
        screen.cursor[2],
    ];
}

export async function cleanup(terminal, binary, rust) {
    const self = fileURLToPath(import.meta.url);
    const inkRecords = [
        await runInkCase('normal-value', { exitError: false, mode: 'normal' }),
        await runInkCase('normal-error', { exitError: true, mode: 'normal' }),
        await runInkCase('destroyed-writer-value', { exitError: false, mode: 'destroy' }),
        await runInkCase('destroyed-writer-error', { exitError: true, mode: 'destroy' }),
        await runInkCase('ended-writer-value', { exitError: false, mode: 'end' }),
        await runInkCase('failed-kitty-write-value', { exitError: false, mode: 'fail-kitty' }),
    ];

    const rustRecords = rust('cleanup')
        .split('\x01')
        .map((entry) => {
            const [
                name,
                outcome,
                rawDisables,
                cleanupRuns,
                cleanupBeforeAlt,
                listenersAfter,
                repeatWrites,
                repeatRaw,
                teardownBytes,
                allBytes,
            ] = entry.split('\0');
            return {
                name,
                outcome,
                rawDisables: Number(rawDisables),
                cleanupRuns: Number(cleanupRuns),
                cleanupBeforeAlt: cleanupBeforeAlt === '1',
                listenersAfter: Number(listenersAfter),
                repeatWrites: Number(repeatWrites),
                repeatRaw: Number(repeatRaw),
                teardownBytes,
                allBytes,
            };
        });

    const inkNormalized = [];
    const rustNormalized = [];
    for (let i = 0; i < inkRecords.length; i++) {
        inkNormalized.push(await normalizeStreamCase(inkRecords[i], terminal));
        rustNormalized.push(await normalizeStreamCase(rustRecords[i], terminal));
    }

    for (const [label, sigName] of [
        ['signal-term', 'SIGTERM'],
        ['signal-int', 'SIGINT'],
    ]) {
        const inkSig = runPtySignal([process.execPath, self, 'pty-signal'], sigName);
        const rustSig = runPtySignal([binary, 'cleanup-pty-signal'], sigName);
        inkNormalized.push(await normalizeSignalCase(label, inkSig, terminal));
        rustNormalized.push(await normalizeSignalCase(label, rustSig, terminal));
    }

    return [inkNormalized, rustNormalized];
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
    if (process.argv[2] === 'pty-signal') {
        function SignalApp() {
            useInput(() => {});
            usePaste(() => {});
            useEffect(
                () => () => {
                    process.stderr.write('CLEANUP\n');
                },
                [],
            );
            return h(Text, null, 'ready-sig');
        }
        const inst = render(h(SignalApp), {
            interactive: true,
            alternateScreen: true,
            kittyKeyboard: { mode: 'enabled' },
            patchConsole: false,
        });
        await inst.waitUntilExit();
    }
}
