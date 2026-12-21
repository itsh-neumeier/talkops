import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
	configurationDiff,
	errorLine,
	keyNeedsAccount,
	lineDiff,
	parseTemplateFile,
	putProvisioningKey
} from '../src/lib/provisioning.ts';
import type { ProvisioningKey } from '../src/lib/api.ts';
test('resetting one programmable key preserves other groups and transport overrides', () => {
	const first: ProvisioningKey = {
		group: 'programmable',
		key: 18,
		type: 'menu',
		value: '',
		label: 'Menu',
		account: 0,
		history_type: 0,
		phonebook: 0
	};
	const second = { ...first, group: 'expansion_1' };
	const state = { endpoint: 'http://pbx/provisioning', keys: [first, second] };
	const reset = putProvisioningKey(state, null, 'programmable', 18);
	assert.equal(reset.endpoint, state.endpoint);
	assert.deepEqual(reset.keys, [second]);
	assert.equal(state.keys.length, 2);
});
test('local actions do not require a SIP account', () => {
	assert.equal(keyNeedsAccount('history'), false);
	assert.equal(keyNeedsAccount('menu'), false);
	assert.equal(keyNeedsAccount('speed_dial'), true);
});
test('configuration preview diff shows added and removed parameter values', () => {
	assert.equal(configurationDiff('a = old\nb = same', 'a = new\nb = same'), '- a = old\n+ a = new');
});
test('the line diff keeps the order and repeated lines', () => {
	assert.equal(lineDiff('a\nb\nc', 'a\nx\nc\nc'), '- b\n+ x\n+ c');
	assert.equal(lineDiff('</a>\n1\n</a>', '</a>\n1'), '- </a>');
	assert.equal(lineDiff('same', 'same'), '');
	const long = (p: string) => Array.from({ length: 3000 }, (_, i) => p + i).join('\n');
	assert.equal(lineDiff(long('a'), long('b')).split('\n').length, 6000);
});
test('a template error names the line of the open file only', () => {
	const error = 'template rendering failed: undefined value (in mac.cfg:96)';
	assert.equal(errorLine(error, 'mac.cfg'), 96);
	assert.equal(errorLine(error, 'common.cfg'), null);
	assert.equal(errorLine('template uses an unsupported variable', 'mac.cfg'), null);
});
test('an imported template needs a model and text files', () => {
	const files = { 'mac.cfg': 'x' };
	assert.deepEqual(parseTemplateFile(JSON.stringify({ model: 't41p', files })), {
		model: 't41p',
		files
	});
	for (const bad of ['x', '{}', '{"model":"a","files":{}}', '{"model":"a","files":{"b":1}}'])
		assert.throws(() => parseTemplateFile(bad));
});
