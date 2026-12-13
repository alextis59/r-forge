import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdtemp, writeFile, rm } from 'node:fs/promises';
import { homedir, tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createInterface } from 'node:readline';

const forge =
  process.env.FORGE_HOME ??
  join(process.env.XDG_CACHE_HOME ?? join(homedir(), '.cache'), 'magic-world', 'forge-2.0.16');
const jar = join(forge, 'forge-gui-desktop-2.0.16-jar-with-dependencies.jar');
export const forgeInstalled = () => existsSync(jar);
const bridge = fileURLToPath(new URL('forge/CommanderBatch.java', import.meta.url));
export const gameSeconds = 90;

// Continue from the committed game index after a timeout or a worker restart.
// Each new JVM gets its own profile and cannot inherit a desktop user's AI settings.
export async function runForge(job, offset, onResult, signal) {
  const dir = await mkdtemp(join(tmpdir(), 'magic-world-match-'));
  let child, watchdog;
  try {
    const input = join(dir, 'input.json');
    await writeFile(
      input,
      JSON.stringify({ decks: job.decks, games: job.games, seed: Number(job.seed), offset }),
    );
    signal.throwIfAborted();
    child = spawn(
      'java',
      [
        '-Xmx1600m',
        '-XX:ActiveProcessorCount=2',
        '-Djava.awt.headless=true',
        '-Dfile.encoding=UTF-8',
        '-Duser.home=' + dir,
        '-cp',
        jar,
        bridge,
        input,
      ],
      {
        cwd: forge,
        stdio: ['ignore', 'pipe', 'pipe'],
        signal,
        killSignal: 'SIGKILL',
        env: {
          ...process.env,
          XDG_CACHE_HOME: join(dir, 'cache'),
          XDG_CONFIG_HOME: join(dir, 'config'),
        },
      },
    );
    const exit = new Promise((resolve) => {
      child.once('error', (error) => resolve({ error }));
      child.once('close', (code) => resolve({ code }));
    });
    // Drain Forge's diagnostics. The structured protocol carries the errors we report.
    child.stderr.resume();
    let index = offset,
      active = false,
      finished = false,
      timeout = false,
      problem;
    function arm(seconds) {
      clearTimeout(watchdog);
      watchdog = setTimeout(() => {
        timeout = true;
        child.kill('SIGKILL');
      }, seconds * 1000);
    }
    arm(120);
    for await (const line of createInterface({ input: child.stdout, crlfDelay: Infinity })) {
      if (!line.startsWith('MW_EVENT ')) continue;
      const match = line.match(/^MW_EVENT (\w+) (.+)$/);
      if (!match) throw Error('Unrecognized engine event.');
      const [, type, json] = match,
        value = JSON.parse(json);
      if (type === 'start' && value === index && !active) {
        active = true;
        arm(gameSeconds);
      } else if (type === 'result' && active && value.index === index) {
        if (
          !['win', 'draw'].includes(value.status) ||
          !Number.isInteger(value.turns) ||
          value.turns < 1 ||
          (value.status === 'win' &&
            (!Number.isInteger(value.winner) || value.winner < 0 || value.winner >= job.decks.length))
        )
          throw Error('Invalid Forge outcome.');
        clearTimeout(watchdog);
        await onResult(value);
        index++;
        active = false;
        arm(120);
      } else if (type === 'unsupported')
        problem = 'Forge has no card implementation for: ' + value.join(', ');
      else if (type === 'invalid') problem = 'Invalid Commander deck: ' + value;
      else if (type === 'failure') problem = 'Forge engine error: ' + value;
      else if (type === 'finished' && index === job.games && !active) finished = true;
      else throw Error('Unexpected engine event order.');
    }
    const ended = await exit;
    signal.throwIfAborted();
    if (problem && !active) throw Error(problem);
    if (active && (timeout || problem)) {
      await onResult({
        index,
        status: timeout ? 'timeout' : 'error',
        detail: timeout ? 'Game exceeded ' + gameSeconds + ' seconds.' : problem,
      });
      return;
    }
    if (!finished || ended.code !== 0)
      throw Error(
        ended.error?.message ??
          'Forge stopped before completing the batch. Check the pinned installation and JDK 17+.',
      );
  } finally {
    clearTimeout(watchdog);
    if (child && child.exitCode === null && !child.signalCode) child.kill('SIGKILL');
    await rm(dir, { recursive: true, force: true });
  }
}
