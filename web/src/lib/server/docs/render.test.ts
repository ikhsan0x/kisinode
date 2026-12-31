import { describe, expect, test } from 'bun:test';
import { frontMatter, render, slugger } from './render.ts';

describe('ids of headings', () => {
	test('are the ones that GitHub makes', () => {
		const slug = slugger();
		expect(slug('Full blocks of everything')).toBe('full-blocks-of-everything');
		expect(slug('The same address on every chain (CREATE3)')).toBe('the-same-address-on-every-chain-create3');
		expect(slug('What it is good for, and what not')).toBe('what-it-is-good-for-and-what-not');
		expect(slug('`kisi_getBlock` & friends')).toBe('kisi_getblock--friends');
	});

	test('are numbered when a heading comes again', () => {
		const slug = slugger();
		expect([slug('Tests'), slug('Tests'), slug('Tests 1'), slug('Tests')]).toEqual(['tests', 'tests-1', 'tests-1-1', 'tests-2']);
	});

	test('come from the words of a heading, without its marks', () => {
		const { headings, html } = render('# A\n\n## The `call` of [CONTRACTS](CONTRACTS.md) **now**');
		expect(headings[1].id).toBe('the-call-of-contracts-now');
		expect(html).toContain('<h2 id="the-call-of-contracts-now">');
		expect(html).toContain('href="#the-call-of-contracts-now"');
	});
});

test('raw HTML is shown as it is written, never passed through', () => {
	const { html, sections } = render('# A\n\nThe <number> here <img src=x onerror=alert(1)>\n\n<script>alert(2)</script>\n\n`<b>`');
	expect(html).not.toContain('<script');
	expect(html).not.toContain('<img');
	expect(html).not.toContain('<number');
	expect(html).toContain('&lt;script&gt;');
	expect(sections[0].text).toContain('<number>');
});

test('tables scroll in a box, and code has a button to copy it', () => {
	const { html } = render('# A\n\n| a |\n|---|\n| b |\n\n```sh\necho "<x>"\n```', { copy: 'Salin' });
	expect(html).toContain('<div class="table" tabindex="0"><table>');
	expect(html).toContain('<code>echo &quot;&lt;x&gt;&quot;</code></pre><button type="button" data-copy>Salin</button>');
});

test('the text is split by headings, for the search', () => {
	const { sections, description, title } = render('# Title\n\nFirst.\n\n## One\n\n- a\n- b\n\n## Two\n\n| c | d |\n|---|---|\n| e | f |');
	expect(title).toBe('Title');
	expect(description).toBe('First.');
	expect(sections).toEqual([
		{ id: '', heading: '', text: 'First.' },
		{ id: 'one', heading: 'One', text: 'a b' },
		{ id: 'two', heading: 'Two', text: 'c d e f' }
	]);
});

test('images are refused', () => {
	expect(() => render('![a](b.png)')).toThrow('no images');
});

test('front matter', () => {
	expect(frontMatter('---\nkip: 1\ntitle: A: b\n---\nText').fields).toEqual({ kip: '1', title: 'A: b' });
	expect(frontMatter('Text').body).toBe('Text');
});
