'use strict';

// Replay sample metrics into requests from a real Codex TUI for the recording.
const { spawn } = require('node:child_process');
const { createInterface } = require('node:readline');
const [binary, config, cwd, mode] = process.argv.slice(2);
const provider = spawn(binary, ['--config', config], { stdio: ['pipe', 'inherit', 'inherit'] });
const states = ['ready', 'ready', 'working', 'working', 'thinking', 'working', 'working', 'ready'];
const totals = [12345, 12345, 12345, 12370, 12413, 12474, 12504, 12515];
const used = [19, 19, 19, 22, 31, 40, 49, 52];
const start = Date.now();

createInterface({ input: process.stdin }).on('line', (line) => {
  const request = JSON.parse(line);
  const snapshot = request.params?._meta?.['com.openai/codex-statusline-state'];
  if (request.method === 'resources/read' && snapshot?.thread) {
    const frame = Math.min(Math.floor((Date.now() - start) / 1000), states.length - 1);
    const output = mode === 'gallery' ? totals.at(-2) + frame * 32 : totals[frame];
    Object.assign(snapshot.thread, {
      model: { display_name: 'GPT-6.1 Sol', provider: 'demo' },
      workspace: { cwd },
      agent: { state: mode === 'gallery' ? 'working' : states[frame] },
      usage: { total: { output_tokens: output }, context: { used_percentage: mode === 'gallery' ? 42 : used[frame] } },
    });
    if (mode === 'cometix') {
      const now = Math.floor(start / 1000);
      snapshot.thread.model.reasoning_level = 'xhigh';
      snapshot.thread.agent.state = 'working';
      snapshot.thread.usage = {
        context: { context_window_size: 1000000, used_tokens: 22700, used_percentage: 2 },
        total: {
          total_input_tokens: 100000, cache_read_input_tokens: 66000,
          output_tokens: 12345 + Math.round((Date.now() - start) * 43 / 1000),
        },
      };
      snapshot.account = { rate_limits: [{
        limit_id: 'codex',
        primary_limit: { window_minutes: 300, used_percent: 13, resets_at: now + 39 * 60 },
        secondary_limit: { window_minutes: 10080, used_percent: 55, resets_at: now + 6048 * 60 },
      }] };
    }
  }
  provider.stdin.write(JSON.stringify(request) + '\n');
}).on('close', () => provider.stdin.end());
provider.on('exit', (code) => process.exit(code ?? 1));
