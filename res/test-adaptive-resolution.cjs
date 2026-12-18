// Test the Sciter selector without a Sciter runtime or a remote machine.
const { readFileSync } = require('node:fs');
const { join } = require('node:path');
const assert = require('node:assert/strict');
const vm = require('node:vm');

const source = readFileSync(join(__dirname, '../src/ui/remote.tis'), 'utf8');
const start = source.indexOf('function adaptiveAspectFill(');
const end = source.indexOf('\nfunction sameAdaptiveGeometry(', start);
assert.ok(start >= 0 && end > start, 'selector must be present');
const context = vm.createContext({ Math });
vm.runInContext(source.slice(start, end), context);
const choose = context.chooseAdaptiveResolution;
const mode = (width, height) => ({ width, height });
const modes = [mode(640, 480), mode(800, 600), mode(1024, 768), mode(1280, 720),
    mode(1600, 900), mode(1920, 1080), mode(2560, 1440), mode(3440, 1440)];

assert.equal(choose(modes, 3440, 1440), modes[7]);
assert.equal(choose(modes, 1720, 720), modes[4]);
assert.equal(choose(modes, 860, 720), modes[1]);
assert.equal(choose(modes, 1720, 1440), modes[2]);
assert.equal(choose(modes, 500, 300), modes[0]);
assert.equal(choose([mode(0, 0), modes[1]], 800, 600), modes[1]);
assert.equal(choose([], 800, 600), null);
assert.equal(choose(null, 800, 600), null);
assert.equal(choose(modes, 0, 600), null);
// A closer aspect ratio avoids letterboxing even when another mode matches height.
assert.equal(context.adaptiveAspectFill(mode(1600, 900), 1280, 720), 1);
assert.equal(context.adaptiveAspectFill(mode(800, 600), 1600, 900), 0.75);
assert.equal(context.adaptiveAspectFill(mode(0, 600), 1600, 900), 0);
assert.equal(choose([mode(1720, 720), mode(1600, 900)], 1720, 720).width, 1720);
console.log('Adaptive resolution selection: all 13 tests passed');
