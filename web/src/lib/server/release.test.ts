import { expect, test } from 'bun:test';
import { isReleased } from './release.ts';

test('the installer says whether there is a release', () => {
	expect(isReleased('#!/bin/sh\nVERSION=0.0.0\nREPO=a\n')).toBe(false);
	expect(isReleased('#!/bin/sh\nVERSION=0.1.0\nREPO=a\n')).toBe(true);
	expect(() => isReleased('#!/bin/sh\n')).toThrow('VERSION=');
});

test('the real installer can be read', () => {
	expect(typeof isReleased()).toBe('boolean');
});
